//! Tiến trình canh (`qcfile.exe --canh`), chạy nền khi đã bật `cai-dat/Thay Explorer.cmd`.
//!
//! App gọi thẳng `explorer.exe /select,...` không đi qua registry nên luôn ra cửa sổ Explorer. Tiến
//! trình này chờ Windows báo có cửa sổ mới: thấy cửa sổ Explorer thì làm trong suốt, đọc thư mục và
//! mục đang chọn, mở ở QCfile rồi đóng nó. Nơi QCfile không mở được (Control Panel, file ZIP, thư
//! viện) thì trả cửa sổ lại nguyên vẹn. Lúc không có cửa sổ nào cần xem thì không có đồng hồ chạy.
//!
//! Windows không có Explorer làm giao diện (`GetShellWindow()` rỗng) thì tiến trình này nghỉ: không đụng
//! cửa sổ nào, không hỏi Explorer, không có đồng hồ chạy. Explorer trở lại thì lần báo cửa sổ kế tiếp
//! được xử lý như thường, không phải quét để biết.
//!
//! Không trông cậy hẳn vào mục Explorer đang chọn: trên máy ảo thử, lần đầu mở một thư mục Explorer
//! không chọn gì cả. Vì vậy tiến trình này đọc luôn câu lệnh của `explorer.exe` vừa được gọi.
//! Ý tưởng học từ rustyfiles (giấy phép MIT): https://github.com/gelenmedya/rustyfiles

use std::{
    cell::{Cell, RefCell},
    env, mem,
    path::{Path, PathBuf},
    process,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{
            COLORREF, CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, TRUE,
            WPARAM,
        },
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IDataObject, IServiceProvider},
            LibraryLoader::GetModuleHandleW,
            Ole::OleInitialize,
            Threading::{CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
            Variant::VARIANT,
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput},
            Shell::{
                IFolderView, IPersistFolder2, IShellBrowser, IShellItem, IShellItemArray,
                IShellView, IShellWindows, SHCreateItemFromIDList,
                SHCreateShellItemArrayFromDataObject, SID_STopLevelBrowser, SVGIO_SELECTION,
                ShellWindows,
            },
            WindowsAndMessaging::{
                CHILDID_SELF, CreateWindowExW, DefWindowProcW, DispatchMessageW,
                EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, EnumWindows, FindWindowExW, GA_ROOT,
                GWL_EXSTYLE, GetAncestor, GetClassNameW, GetLayeredWindowAttributes, GetMessageW,
                GetWindowLongPtrW, GetWindowThreadProcessId, HWND_MESSAGE, IsWindow,
                IsWindowVisible, KillTimer, LWA_ALPHA, MSG, OBJID_WINDOW, PostMessageW,
                PostQuitMessage, RegisterClassW, SetLayeredWindowAttributes, SetTimer,
                SetWindowLongPtrW, WINDOW_EX_STYLE, WINDOW_STYLE, WINEVENT_OUTOFCONTEXT,
                WINEVENT_SKIPOWNPROCESS, WM_CLOSE, WM_DESTROY, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
            },
        },
    },
    core::{BOOL, Interface, PCWSTR, Result, w},
};

use super::send_to_window;
use crate::{
    model::place,
    win::{command_line, has_shell, item_path},
};

pub const SWITCH: &str = "--canh";
/// Bảo tiến trình canh dừng, chờ tới khi nó thoát hẳn.
pub const STOP: &str = "--thoi-canh";

const CLASS: PCWSTR = w!("QCfileCanh");
/// Nhịp xem lại, chỉ chạy khi có cửa sổ đang chờ.
const BEAT: u32 = 40;
/// Không đọc được cửa sổ sau chừng này thì trả lại.
const GIVE_UP: Duration = Duration::from_secs(4);
/// Nơi QCfile không mở được phải đứng yên chừng này mới tính: lúc mới mở Explorer có thể chưa tới nơi.
const SETTLE: Duration = Duration::from_millis(250);
/// Thư mục mở ngay; mục đang chọn tới sau thì chờ thêm lâu nhất chừng này.
const SELECT: Duration = Duration::from_millis(1500);
/// QCfile không mở được, hoặc Explorer không chịu đóng, sau chừng này: trả cửa sổ lại.
const FINISH: Duration = Duration::from_secs(8);

/// Đã có lời gọi mà không thấy cửa sổ mới sau chừng này thì mở thẳng ở QCfile. Gặp khi app gọi đúng
/// lúc cửa sổ Explorer trước đang đóng: Explorer bỏ mất lời gọi đó.
const UNSEEN: Duration = Duration::from_millis(2500);

const SENDING: u8 = 0;
const SENT: u8 = 1;
const FAILED: u8 = 2;

/// Một cửa sổ Explorer đang trong suốt.
struct Caught {
    window: HWND,
    /// Cửa sổ vốn không có kiểu này, trả lại thì phải gỡ.
    layered: bool,
    since: Instant,
    /// Thấy nơi không mở được từ lúc nào.
    elsewhere: Option<Instant>,
    delivery: Option<Delivery>,
    closing: Option<Instant>,
}

/// Việc mở ở QCfile, chạy ở luồng riêng vì QCfile có thể đang bận.
struct Delivery {
    folder: PathBuf,
    since: Instant,
    /// Gửi các mục cần chọn. Bỏ đi là không chọn gì.
    items: Option<Sender<Vec<PathBuf>>>,
    state: Arc<AtomicU8>,
}

/// Một lần gọi thẳng `explorer.exe`, đọc từ câu lệnh.
struct Asked {
    path: PathBuf,
    /// Bảo chọn mục này trong thư mục chứa nó, không phải mở nó.
    is_item: bool,
    since: Instant,
}

impl Asked {
    fn folder(&self) -> Option<&Path> {
        if self.is_item {
            self.path.parent()
        } else {
            Some(&self.path)
        }
    }
}

enum Look {
    NotReady,
    Elsewhere,
    Folder(PathBuf, Vec<PathBuf>),
}

thread_local! {
    static HOST: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static CAUGHT: RefCell<Vec<Caught>> = const { RefCell::new(Vec::new()) };
    /// Các cửa sổ đã xem hoặc có từ trước, không đụng tới nữa.
    static SEEN: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
    /// Các lần gọi `explorer.exe` chưa thấy cửa sổ.
    static ASKED: RefCell<Vec<Asked>> = const { RefCell::new(Vec::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

pub fn run() -> Result<()> {
    // SAFETY: con trỏ truyền vào là chuỗi tĩnh hoặc biến cục bộ còn sống khi gọi. Mutex giữ tới khi
    // tiến trình thoát.
    unsafe {
        let _mutex = CreateMutexW(None, false, w!("Local\\QCfile-canh"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = OleInitialize(None);
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(host_proc),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        let host = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            CLASS,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        )?;
        HOST.set(host);
        // Nghe trước rồi mới đếm cửa sổ có sẵn: tin báo chỉ tới trong vòng nhận tin ở dưới.
        let hook = SetWinEventHook(
            EVENT_OBJECT_CREATE,
            EVENT_OBJECT_SHOW,
            None,
            Some(on_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        if hook.is_invalid() {
            return Ok(());
        }
        let _ = EnumWindows(Some(skip_existing), LPARAM(0));
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
        let _ = UnhookWinEvent(hook);
    }
    CAUGHT.take().into_iter().for_each(give_back);
    Ok(())
}

pub fn stop() {
    // SAFETY: chỉ dùng cửa sổ và tiến trình vừa tìm được; handle đóng lại đúng một lần.
    unsafe {
        let Ok(host) = FindWindowExW(Some(HWND_MESSAGE), None, CLASS, None) else {
            return;
        };
        let mut id = 0;
        GetWindowThreadProcessId(host, Some(&mut id));
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, id);
        let _ = PostMessageW(Some(host), WM_CLOSE, WPARAM(0), LPARAM(0));
        if let Ok(process) = process {
            WaitForSingleObject(process, 5000);
            let _ = CloseHandle(process);
        }
    }
}

extern "system" fn host_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: các hàm nhận đúng tham số Windows vừa đưa vào.
    unsafe {
        match message {
            WM_TIMER => check(),
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

fn is_explorer(window: HWND) -> bool {
    class_is(window, "CabinetWClass")
}

fn class_is(window: HWND, name: &str) -> bool {
    let mut class = [0u16; 32];
    // SAFETY: bộ đệm cục bộ; cửa sổ đã mất thì hàm trả về 0.
    let length = unsafe { GetClassNameW(window, &mut class) } as usize;
    String::from_utf16_lossy(&class[..length]) == name
}

extern "system" fn skip_existing(window: HWND, _: LPARAM) -> BOOL {
    // SAFETY: Windows đưa vào một cửa sổ đang có.
    if is_explorer(window) && unsafe { IsWindowVisible(window) }.as_bool() {
        SEEN.with_borrow_mut(|seen| seen.push(window));
        // Lần canh trước bị tắt ngang, để lại cửa sổ trong suốt.
        let mut alpha = 255;
        // SAFETY: `alpha` là biến cục bộ.
        let read = unsafe { GetLayeredWindowAttributes(window, None, Some(&mut alpha), None) };
        if read.is_ok() && alpha == 0 {
            unveil(window, true);
        }
    }
    TRUE
}

extern "system" fn on_event(
    _: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    // Tin này tới với mọi cửa sổ của mọi app: loại sớm cho nhẹ.
    if object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 {
        return;
    }
    match event {
        // `explorer.exe` vừa được gọi tạo cửa sổ ngầm này, rồi thoát trước khi cửa sổ thật hiện.
        EVENT_OBJECT_CREATE if class_is(window, "OleMainThreadWndClass") => remember(window),
        EVENT_OBJECT_SHOW if is_explorer(window) => catch(window),
        _ => {}
    }
}

fn remember(window: HWND) {
    if !has_shell() {
        return;
    }
    let mut id = 0;
    // SAFETY: `id` là biến cục bộ.
    unsafe { GetWindowThreadProcessId(window, Some(&mut id)) };
    let Some(command) = command_line(id) else {
        return;
    };
    let (path, is_item) = if let Some(item) = place::asked_item(&command) {
        (PathBuf::from(item), true)
    } else if let Some(folder) = place::asked_folder(&command) {
        let path = place::named(&folder).unwrap_or_else(|| folder.into());
        (path, false)
    } else {
        return;
    };
    ASKED.with_borrow_mut(|known| {
        known.push(Asked {
            path,
            is_item,
            since: Instant::now(),
        });
    });
    start_clock();
}

/// Lần gọi ứng với thư mục này. Mỗi lần gọi chỉ dùng một lần.
fn asked_in(folder: &Path) -> Option<Asked> {
    ASKED.with_borrow_mut(|known| {
        let is_here = |asked: &Asked| {
            asked
                .folder()
                .is_some_and(|other| place::is_same(other, folder))
        };
        let index = known.iter().position(is_here)?;
        Some(known.remove(index))
    })
}

fn catch(window: HWND) {
    // SAFETY: các hàm nhận cửa sổ đã mất thì chỉ trả về lỗi.
    unsafe {
        if GetAncestor(window, GA_ROOT) != window {
            return;
        }
        let known = SEEN.with_borrow_mut(|seen| {
            seen.retain(|old| IsWindow(Some(*old)).as_bool());
            let known = seen.contains(&window);
            if !known {
                seen.push(window);
            }
            known
        });
        // Đang nghỉ: đã ghi là thấy rồi, nên Explorer trở lại cũng để yên cửa sổ này.
        if known || !has_shell() {
            return;
        }
        // Làm trong suốt chứ không ẩn: ẩn thì mất quyền đứng trước, trả lại sẽ nằm sau app khác.
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        let layered = style & WS_EX_LAYERED.0 as isize == 0;
        if layered {
            SetWindowLongPtrW(window, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        }
        // Cửa sổ chạy quyền quản trị không cho đụng vào: để yên.
        if SetLayeredWindowAttributes(window, COLORREF(0), 0, LWA_ALPHA).is_err() {
            return;
        }
        CAUGHT.with_borrow_mut(|caught| {
            caught.push(Caught {
                window,
                layered,
                since: Instant::now(),
                elsewhere: None,
                delivery: None,
                closing: None,
            });
        });
    }
    start_clock();
}

fn start_clock() {
    // SAFETY: đồng hồ của chính cửa sổ này, đang chạy thì chỉ đặt lại nhịp.
    unsafe { SetTimer(Some(HOST.get()), 1, BEAT, None) };
}

fn unveil(window: HWND, layered: bool) {
    // SAFETY: cửa sổ đã mất thì các hàm chỉ trả về lỗi.
    unsafe {
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
        if layered {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
            SetWindowLongPtrW(window, GWL_EXSTYLE, style & !(WS_EX_LAYERED.0 as isize));
        }
    }
}

fn give_back(caught: Caught) {
    unveil(caught.window, caught.layered);
}

/// Explorer vừa thôi làm giao diện: trả lại các cửa sổ đang giữ, bỏ các lời gọi dở, tắt đồng hồ.
fn rest() {
    // SAFETY: đồng hồ của chính cửa sổ này.
    let _ = unsafe { KillTimer(Some(HOST.get()), 1) };
    CAUGHT.take().into_iter().for_each(give_back);
    ASKED.take();
}

/// Xem lại từng cửa sổ đang chờ. Trong lúc hỏi Explorer, Windows có thể gọi lại vào đây hoặc báo cửa sổ
/// mới, nên không được giữ `CAUGHT` khi hỏi.
fn check() {
    if BUSY.replace(true) {
        return;
    }
    if !has_shell() {
        rest();
        BUSY.set(false);
        return;
    }
    let left: Vec<Caught> = CAUGHT.take().into_iter().filter_map(step).collect();
    let is_quiet = CAUGHT.with_borrow_mut(|caught| {
        caught.extend(left);
        caught.is_empty()
    });
    let unseen: Vec<_> = ASKED.with_borrow_mut(|known| {
        known
            .extract_if(.., |asked| asked.since.elapsed() >= UNSEEN)
            .collect()
    });
    unseen.into_iter().for_each(open_directly);
    if is_quiet && ASKED.with_borrow(Vec::is_empty) {
        // SAFETY: đồng hồ của chính cửa sổ này.
        let _ = unsafe { KillTimer(Some(HOST.get()), 1) };
    }
    BUSY.set(false);
}

/// `None` là đã xong với cửa sổ này: nó đã đóng, hoặc đã được trả lại.
fn step(mut caught: Caught) -> Option<Caught> {
    // SAFETY: hàm chỉ hỏi cửa sổ còn không.
    if !unsafe { IsWindow(Some(caught.window)) }.as_bool() {
        return None;
    }
    let Some(delivery) = &mut caught.delivery else {
        let is_over = match look(caught.window) {
            Look::Folder(folder, items) => {
                let asked = asked_in(&folder);
                let mut delivery = deliver(folder);
                match asked {
                    Some(asked) if asked.is_item => delivery.choose(vec![asked.path]),
                    // Chỉ bảo mở thư mục: không phải chờ mục nào.
                    Some(_) => delivery.items = None,
                    None => delivery.choose(items),
                }
                caught.delivery = Some(delivery);
                return Some(caught);
            }
            Look::Elsewhere => {
                caught.elsewhere.get_or_insert_with(Instant::now).elapsed() >= SETTLE
            }
            Look::NotReady => caught.since.elapsed() >= GIVE_UP,
        };
        if is_over {
            give_back(caught);
            return None;
        }
        return Some(caught);
    };
    if delivery.items.is_some() {
        match look(caught.window) {
            Look::Folder(folder, items) if folder == delivery.folder => delivery.choose(items),
            _ => {}
        }
        if delivery.since.elapsed() >= SELECT {
            delivery.items = None;
        }
    }
    let state = delivery.state.load(Ordering::Acquire);
    if state == FAILED || delivery.since.elapsed() >= FINISH {
        give_back(caught);
        return None;
    }
    if delivery.items.is_none() && state == SENT && caught.closing.is_none() {
        caught.closing = Some(Instant::now());
        // SAFETY: cửa sổ vừa được kiểm tra là còn.
        let _ = unsafe { PostMessageW(Some(caught.window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    Some(caught)
}

impl Delivery {
    fn choose(&mut self, items: Vec<PathBuf>) {
        if !items.is_empty()
            && let Some(sender) = self.items.take()
        {
            let _ = sender.send(items);
        }
    }
}

fn deliver(folder: PathBuf) -> Delivery {
    let (sender, receiver) = channel();
    let state = Arc::new(AtomicU8::new(SENDING));
    let (path, shared) = (folder.clone(), state.clone());
    let made = thread::Builder::new()
        .name("mo-qcfile".into())
        .spawn(move || open(path, &receiver, &shared));
    if made.is_err() {
        state.store(FAILED, Ordering::Release);
    }
    Delivery {
        folder,
        since: Instant::now(),
        items: Some(sender),
        state,
    }
}

fn open_directly(asked: Asked) {
    let _ = thread::Builder::new()
        .name("mo-qcfile".into())
        .spawn(move || {
            let Some(folder) = asked.folder().map(Path::to_owned) else {
                return;
            };
            // Ổ mạng đã mất có thể làm câu hỏi này lâu, nên hỏi ở luồng riêng.
            let is_there = place::is_virtual(&folder)
                || folder.is_absolute() && folder.is_dir() && asked.path.exists();
            if !is_there {
                return;
            }
            let (sender, receiver) = channel();
            if asked.is_item {
                let _ = sender.send(vec![asked.path]);
            }
            drop(sender);
            open(folder, &receiver, &AtomicU8::new(SENDING));
        });
}

fn open(folder: PathBuf, items: &Receiver<Vec<PathBuf>>, state: &AtomicU8) {
    come_forward();
    let is_open = send_to_window(1, [&*folder].into_iter())
        || env::current_exe()
            .and_then(|exe| process::Command::new(exe).arg(&folder).spawn())
            .is_ok();
    state.store(if is_open { SENT } else { FAILED }, Ordering::Release);
    let Ok(items) = items.recv() else {
        return;
    };
    // This PC và Thùng rác không có mục nào để chọn theo tên.
    if !is_open || place::is_virtual(&folder) {
        return;
    }
    // Đi theo thư mục đã mở, để không lệch cách viết đường dẫn.
    let items: Vec<PathBuf> = items
        .iter()
        .filter_map(|item| Some(folder.join(item.file_name()?)))
        .collect();
    // Cửa sổ chính vừa được gọi có thể chưa hiện.
    let start = Instant::now();
    while !send_to_window(2, items.iter().map(PathBuf::as_path)) && start.elapsed() < FINISH {
        thread::sleep(Duration::from_millis(50));
    }
}

/// Windows chỉ cho app vừa nhận chuột hay phím đưa cửa sổ lên trước. Gửi một tin chuột rỗng, không di
/// chuyển và không bấm gì, để QCfile hiện lên trước chứ không nhấp nháy dưới taskbar.
pub fn come_forward() {
    let nothing = INPUT {
        r#type: INPUT_MOUSE,
        ..Default::default()
    };
    // SAFETY: tin nằm trong biến cục bộ, đúng cỡ.
    unsafe { SendInput(&[nothing], mem::size_of::<INPUT>() as i32) };
}

/// Cửa sổ Explorer này đang ở đâu, đang chọn gì.
fn look(window: HWND) -> Look {
    let Some((view, item)) = view_of(window) else {
        return Look::NotReady;
    };
    let path = item_path(&item);
    if let Some(path) = path.to_str().and_then(place::named) {
        return Look::Folder(path, Vec::new());
    }
    // Bên trong file ZIP và thư viện cũng có đường dẫn, nhưng không phải thư mục thật.
    if !path.is_absolute() || !path.is_dir() {
        return Look::Elsewhere;
    }
    Look::Folder(path, selected(&view).unwrap_or_default())
}

fn view_of(window: HWND) -> Option<(IShellView, IShellItem)> {
    // SAFETY: COM đã bật; mọi con trỏ sống tới hết lời gọi, mã thư mục được trả lại đúng một lần.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        for index in 0..windows.Count().ok()? {
            let browser = windows
                .Item(&VARIANT::from(index))
                .and_then(|item| item.cast::<IServiceProvider>())
                .and_then(|item| item.QueryService::<IShellBrowser>(&SID_STopLevelBrowser));
            let Ok(browser) = browser else {
                continue;
            };
            if browser.GetWindow().map(|own| GetAncestor(own, GA_ROOT)) != Ok(window) {
                continue;
            }
            let view = browser.QueryActiveShellView().ok()?;
            let folder: IPersistFolder2 = view.cast::<IFolderView>().ok()?.GetFolder().ok()?;
            let id = folder.GetCurFolder().ok()?;
            let item = SHCreateItemFromIDList(id);
            CoTaskMemFree(Some(id.cast_const().cast()));
            return Some((view, item.ok()?));
        }
    }
    None
}

fn selected(view: &IShellView) -> Result<Vec<PathBuf>> {
    // SAFETY: `view` còn sống; không chọn gì thì Explorer trả về lỗi.
    unsafe {
        let data: IDataObject = view.GetItemObject(SVGIO_SELECTION)?;
        let items: IShellItemArray = SHCreateShellItemArrayFromDataObject(&data)?;
        (0..items.GetCount()?)
            .map(|index| Ok(item_path(&items.GetItemAt(index)?)))
            .collect()
    }
}
