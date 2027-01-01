//! Mở file bằng app khác, hộp "Mở bằng", hộp Thuộc tính. Chạy ở luồng riêng: các lệnh này có thể chậm.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND, LPARAM, TRUE},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, IPersistFile, STGM_READ,
        },
        System::StationsAndDesktops::{
            CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, OpenInputDesktop,
        },
        System::Threading::{GetCurrentProcessId, GetCurrentThreadId},
        UI::{
            Shell::{
                ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW, IShellLinkW, OAIF_EXEC,
                OPENASINFO, SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
                SHOpenWithDialog, ShellExecuteExW, ShellLink,
            },
            WindowsAndMessaging::{
                DispatchMessageW, EnumThreadWindows, EnumWindows, GetClassNameW,
                GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, IsWindowVisible,
                KillTimer, MSG, SW_SHOWNORMAL, SetTimer, TranslateMessage, WM_TIMER,
            },
        },
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR},
};

use super::{Event, previewer::is_from_internet, worker::Mailbox};
use crate::win::{command_line, from_wide, has_shell};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum How {
    Default,
    With,
    Properties,
}

pub fn open(mail: Mailbox, path: PathBuf, how: How) {
    let _ = thread::Builder::new()
        .name("mo-file".into())
        .spawn(move || {
            // SAFETY: bật COM cho luồng này, tắt lại trước khi luồng kết thúc.
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            let target = link_target(&path).filter(|_| how == How::Default);
            match target.filter(|target| target.is_dir()) {
                Some(folder) => mail.send(Event::Folder(folder)),
                None => run(&mail, &path, how),
            }
            if com {
                // SAFETY: đi cặp với lần bật thành công.
                unsafe { CoUninitialize() };
            }
        });
}

/// Nơi lối tắt `.lnk` dẫn tới. Chỉ đọc đường dẫn ghi trong lối tắt, không nhờ Windows đi tìm đích đã
/// mất.
fn link_target(path: &Path) -> Option<PathBuf> {
    if !path.extension()?.eq_ignore_ascii_case("lnk") {
        return None;
    }
    let mut buffer = [0u16; 1024];
    // SAFETY: COM đã bật trên luồng này; chuỗi và bộ đệm sống tới hết lời gọi.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)
            .ok()?;
        link.GetPath(&mut buffer, std::ptr::null_mut(), 0).ok()?;
    }
    Some(PathBuf::from(from_wide(&buffer))).filter(|target| target.is_absolute())
}

/// Vì sao bấm mở mà không có gì hiện ra. Chỉ báo khi Explorer không làm giao diện.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// File tải từ mạng, Windows hủy mà không thấy hộp nào.
    Blocked,
    Cancelled,
    Zip,
    /// Loại file khác mà Windows giao cho Explorer.
    NeedsExplorer,
}

/// Mở file này có phải là gọi `explorer.exe` không.
fn needs_explorer(path: &Path) -> Option<Refusal> {
    let extension = path.extension()?;
    let is_zip = extension.eq_ignore_ascii_case("zip");
    let mut dotted = OsString::from(".");
    dotted.push(extension);
    let mut buffer = [0u16; 1024];
    let mut size = buffer.len() as u32;
    // SAFETY: chuỗi, bộ đệm và cỡ của nó sống tới hết lời gọi.
    let asked = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_EXECUTABLE,
            &HSTRING::from(dotted.as_os_str()),
            PCWSTR::null(),
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut size,
        )
    };
    let app = PathBuf::from(from_wide(&buffer));
    let is_explorer = asked.is_ok()
        && app
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("explorer.exe"));
    match (is_zip, is_explorer) {
        (true, true) => Some(Refusal::Zip),
        // Windows không nói app nào mở ZIP: đó là bộ xem ZIP có sẵn, cũng của Explorer.
        (true, false) if asked.is_err() => Some(Refusal::Zip),
        (false, true) => Some(Refusal::NeedsExplorer),
        _ => None,
    }
}

const BEAT: Duration = Duration::from_millis(40);
/// Hộp hiện ngắn hơn chừng này thì chưa ai kịp đọc và bấm: không có Explorer, hộp của SmartScreen có khi
/// lên phía trước một thoáng rồi tự mất.
const READ: Duration = Duration::from_millis(700);

/// Canh xem Windows có hiện hộp hỏi nào trong lúc mở file không.
struct BoxWatch {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<bool>>,
}

impl BoxWatch {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        // Hộp của Windows có thể nằm trên luồng khác của QCfile, nên xem cả tiến trình.
        let before = own_windows();
        let thread = thread::Builder::new()
            .name("canh-hop-hoi".into())
            .spawn(move || {
                let mut seen = Duration::ZERO;
                while !flag.load(Ordering::Relaxed) {
                    if own_windows().iter().any(|new| !before.contains(new)) || is_asking() {
                        seen += BEAT;
                    }
                    thread::sleep(BEAT);
                }
                seen >= READ
            });
        Self {
            stop,
            thread: thread.ok(),
        }
    }

    fn saw_box(mut self) -> bool {
        self.stop.store(true, Ordering::Relaxed);
        self.thread
            .take()
            .is_some_and(|thread| thread.join().unwrap_or(false))
    }
}

/// Các hộp thoại đang hiện của tiến trình này.
fn own_windows() -> Vec<isize> {
    let mut found: Vec<isize> = Vec::new();
    // SAFETY: `found` còn sống tới hết lời gọi.
    let _ = unsafe { EnumWindows(Some(add_own), LPARAM(&raw mut found as isize)) };
    found
}

/// Trong lúc mở file, Windows còn tạo các cửa sổ phụ mà người dùng không thấy.
fn is_dialog(window: HWND) -> bool {
    let mut class = [0u16; 32];
    // SAFETY: bộ đệm cục bộ; cửa sổ đã mất thì các hàm trả về 0.
    unsafe {
        let length = GetClassNameW(window, &mut class) as usize;
        String::from_utf16_lossy(&class[..length]) == "#32770" && IsWindowVisible(window).as_bool()
    }
}

extern "system" fn add_own(window: HWND, found: LPARAM) -> BOOL {
    let mut process = 0;
    // SAFETY: `found` trỏ tới biến cục bộ của `own_windows`, còn sống trong lúc đếm.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut process));
        if process == GetCurrentProcessId() && is_dialog(window) {
            (*(found.0 as *mut Vec<isize>)).push(window.0 as isize);
        }
    }
    TRUE
}

/// Hộp của UAC (màn hình riêng, app không mở được) hoặc của SmartScreen đang ở trước.
fn is_asking() -> bool {
    // SAFETY: handle đóng lại đúng một lần; cửa sổ đã mất thì số tiến trình là 0.
    unsafe {
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
            Ok(desktop) => _ = CloseDesktop(desktop),
            Err(_) => return true,
        }
        let mut process = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process));
        process != 0
            && command_line(process).is_some_and(|command| {
                let command = command.to_lowercase();
                command.contains("smartscreen.exe") || command.contains("consent.exe")
            })
    }
}

fn run(mail: &Mailbox, path: &Path, how: How) {
    let owner = mail.window();
    let has_explorer = how != How::Default || has_shell();
    let target = if has_explorer {
        None
    } else {
        Some(link_target(path).unwrap_or_else(|| path.to_owned()))
    };
    if let Some(target) = &target
        && let Some(why) = needs_explorer(target)
    {
        mail.send(Event::Refused(target.clone(), why));
        return;
    }
    let file = HSTRING::from(path.as_os_str());
    let folder = HSTRING::from(path.parent().unwrap_or(path).as_os_str());
    let verb = HSTRING::from(match how {
        How::Properties => "properties",
        _ => "",
    });
    if how == How::With {
        let info = OPENASINFO {
            pcszFile: PCWSTR(file.as_ptr()),
            pcszClass: PCWSTR::null(),
            oaifInFlags: OAIF_EXEC,
        };
        // SAFETY: chuỗi trong `info` sống tới hết lời gọi.
        let _ = unsafe { SHOpenWithDialog(Some(owner), &info) };
        return;
    }
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC
            | if how == How::Properties {
                SEE_MASK_INVOKEIDLIST
            } else {
                0
            },
        hwnd: owner,
        lpVerb: if verb.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(verb.as_ptr())
        },
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    let watch = target.as_ref().map(|_| BoxWatch::start());
    // SAFETY: các chuỗi trong `info` sống tới hết lời gọi. Lỗi thì Windows tự báo, trừ lỗi "đã hủy".
    let result = unsafe { ShellExecuteExW(&mut info) };
    let saw_box = watch.is_some_and(BoxWatch::saw_box);
    if let (Some(target), Err(error)) = (target, &result)
        && error.code() == ERROR_CANCELLED.to_hresult()
        && !saw_box
    {
        let why = if is_from_internet(&target) {
            Refusal::Blocked
        } else {
            Refusal::Cancelled
        };
        mail.send(Event::Refused(target, why));
    }
    if result.is_ok() && how == How::Properties {
        wait_for_windows(this_thread, || 4);
    }
}

extern "system" fn count_visible(window: HWND, total: LPARAM) -> BOOL {
    // SAFETY: `total` trỏ tới biến cục bộ của `count_windows`, còn sống trong lúc đếm.
    unsafe {
        if IsWindowVisible(window).as_bool() {
            *(total.0 as *mut u32) += 1;
        }
    }
    TRUE
}

fn count_windows(threads: &[u32]) -> u32 {
    let mut windows = 0u32;
    for thread in threads {
        let total = LPARAM(&raw mut windows as isize);
        // SAFETY: `windows` còn sống tới hết lời gọi; luồng đã thoát thì không có cửa sổ nào.
        let _ = unsafe { EnumThreadWindows(*thread, Some(count_visible), total) };
    }
    windows
}

/// Hộp Thuộc tính sống trên luồng đã mở nó: giữ luồng tới khi các hộp đã đóng được một lúc.
/// `patience` là số nửa giây phải chờ sau khi không còn hộp nào; `threads` là các luồng cần xem.
pub fn wait_for_windows(threads: impl Fn() -> Vec<u32>, patience: impl Fn() -> u32) {
    let mut message = MSG::default();
    let mut idle = 0;
    // SAFETY: vòng nhận tin thường; đồng hồ được tắt khi xong.
    unsafe {
        let timer = SetTimer(None, 0, 500, None);
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
            if message.message == WM_TIMER && message.hwnd.is_invalid() {
                let windows = count_windows(&threads());
                idle = if windows == 0 { idle + 1 } else { 0 };
                if idle >= patience() {
                    break;
                }
            }
        }
        let _ = KillTimer(None, timer);
    }
}

pub fn this_thread() -> Vec<u32> {
    // SAFETY: hàm không có điều kiện gì.
    vec![unsafe { GetCurrentThreadId() }]
}
