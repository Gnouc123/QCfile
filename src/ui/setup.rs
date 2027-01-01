//! Cài, cập nhật, gỡ QCfile và thay File Explorer, từ menu của app hoặc dòng lệnh.
//!
//! - `--cai [--thay] [--im]`: cài hoặc cập nhật; `--thay` thì thay luôn File Explorer.
//! - `--go [--im]`: trả về File Explorer rồi gỡ.
//! - `--chep-cai`, `--xoa-cai`: phần cần quyền quản trị, do hai lệnh trên tự gọi.
//!
//! `--im` thì không hiện hộp nào, chỉ trả mã lỗi.

use std::{env, mem, path::Path, process::Command as Process};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED, HWND, LPARAM, WAIT_OBJECT_0, WPARAM},
        System::{
            Ole::OleInitialize,
            Threading::{
                GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
            },
        },
        UI::{
            Shell::{
                SEE_MASK_NOCLOSEPROCESS, SEE_MASK_NOZONECHECKS, SHELLEXECUTEINFOW, ShellExecuteExW,
            },
            WindowsAndMessaging::{
                FindWindowW, GetPropW, GetWindowThreadProcessId, PostMessageW, SW_HIDE, WM_CLOSE,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use super::{BUSY_MARK, CLASS_NAME, Ui, catcher, dialogs::Dialog, dialogs::info};
use crate::{
    model::{place, setup::should_offer},
    ops::install,
    win::explain,
};

const INSTALL: &str = "--cai";
const REPLACE: &str = "--thay";
const REMOVE: &str = "--go";
const QUIET: &str = "--im";
const COPY: &str = "--chep-cai";
const ERASE: &str = "--xoa-cai";
const VERSION: &str = env!("CARGO_PKG_VERSION");

type Done = Result<(), String>;

/// Chạy lệnh cài đặt trên dòng lệnh, nếu có. Trả về mã thoát.
pub fn run() -> Option<i32> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let has = |switch: &str| arguments.iter().any(|text| text == switch);
    let (title, done) = match arguments.first()?.as_str() {
        COPY => return Some(i32::from(install::copy_self().is_err())),
        ERASE => return Some(i32::from(install::remove_self().is_err())),
        INSTALL => {
            start();
            let done = install(has(REPLACE));
            if done.is_ok() && !has(QUIET) {
                launch(&[]);
            }
            ("Chưa cài được QCfile", done)
        }
        REMOVE => {
            start();
            if !has(QUIET) && !agrees_to_remove() {
                return Some(0);
            }
            let done = remove();
            if done.is_ok() && !has(QUIET) {
                let text = "Thư mục lại mở bằng File Explorer. Cài đặt và nhật ký còn trong \
                            %LOCALAPPDATA%\\QCfile, muốn bỏ hẳn thì xóa thư mục đó.";
                info(HWND::default(), "Đã gỡ QCfile", text);
            }
            ("Chưa gỡ được QCfile", done)
        }
        _ => return None,
    };
    let Err(why) = done else {
        return Some(0);
    };
    if !has(QUIET) {
        info(HWND::default(), title, &why);
    }
    Some(1)
}

fn start() {
    // SAFETY: bật COM cho luồng này, giữ tới khi tiến trình thoát.
    let _ = unsafe { OleInitialize(None) };
}

/// Mở app từ file mới tải về trong khi máy đã cài bản cũ: hỏi cập nhật. `true` là đã cập nhật và mở
/// bản đã cài.
pub fn offered() -> bool {
    if env::args_os().len() > 1 || env::var_os("QCFILE_DU_LIEU").is_some() {
        return false;
    }
    let Ok(own) = env::current_exe() else {
        return false;
    };
    let (installed, replacing) = (install::installed(), install::replacing());
    let known = installed
        .as_ref()
        .map(|(exe, version)| (exe.as_path(), version.as_str()));
    if !should_offer(&own, VERSION, known, replacing.as_deref()) {
        return false;
    }
    let text = match &installed {
        Some((_, old)) => format!("Máy đang cài bản {old}."),
        None => "Máy đang dùng một bản QCfile khác để mở thư mục.".to_owned(),
    };
    let dialog = Dialog {
        title: &format!("Cập nhật lên QCfile {VERSION}?"),
        text: &text,
        buttons: &[
            "Cập nhật\nGiữ nguyên cài đặt và các tab. Windows sẽ hỏi quyền một lần.",
            "Chỉ mở, chưa cập nhật",
        ],
        ..Default::default()
    };
    if dialog.show(HWND::default()).0 != Some(0) {
        return false;
    }
    start();
    match install(false) {
        Ok(()) => launch(&[]),
        Err(why) => {
            info(HWND::default(), "Chưa cập nhật được QCfile", &why);
            false
        }
    }
}

/// Mở bản đã cài.
fn launch(arguments: &[&str]) -> bool {
    install::exe().is_some_and(|exe| Process::new(exe).args(arguments).spawn().is_ok())
}

/// Chép file trước rồi mới đổi registry và mở lại: người dùng từ chối quyền thì chưa có gì thay đổi.
fn install(replace: bool) -> Done {
    let exe = install::exe().ok_or("Không thấy thư mục Program Files.")?;
    refuse_when_busy()?;
    let replace = replace || install::replacing().is_some();
    as_admin(COPY)?;
    close_window()?;
    catcher::stop();
    let done = install::register(&exe).and(if replace {
        install::replace_explorer(&exe)
    } else {
        Ok(())
    });
    // Ghi dở thì vẫn phải có phần canh: thư mục đang mở bằng QCfile, bản cũ hoặc bản mới.
    if install::replacing().is_some() {
        launch(&[catcher::SWITCH]);
    }
    done
}

/// Trả về File Explorer trước, rồi mới xóa file, để lúc nào bấm vào thư mục cũng mở được.
fn remove() -> Done {
    refuse_when_busy()?;
    install::give_back()?;
    catcher::stop();
    close_window()?;
    as_admin(ERASE)?;
    install::unregister()
}

fn window() -> Option<HWND> {
    // SAFETY: tên lớp là chuỗi tĩnh.
    unsafe { FindWindowW(CLASS_NAME, None) }.ok()
}

fn refuse_when_busy() -> Done {
    // SAFETY: chỉ hỏi dấu của cửa sổ vừa tìm được.
    let is_busy =
        window().is_some_and(|window| !unsafe { GetPropW(window, BUSY_MARK) }.is_invalid());
    if is_busy {
        return Err("QCfile đang chép, chuyển hoặc xóa file. Hãy chờ xong rồi thử lại.".into());
    }
    Ok(())
}

/// Đóng cửa sổ đang mở, chờ tới khi nó lưu cài đặt và thoát hẳn.
fn close_window() -> Done {
    const WAIT: u32 = 15_000;
    let Some(window) = window() else {
        return Ok(());
    };
    let mut id = 0;
    // SAFETY: cửa sổ đã mất thì các hàm chỉ báo lỗi; handle đóng lại đúng một lần.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut id));
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, id) else {
            return Ok(());
        };
        let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        let waited = WaitForSingleObject(process, WAIT);
        let _ = CloseHandle(process);
        if waited != WAIT_OBJECT_0 {
            return Err("Cửa sổ QCfile đang mở không đóng lại. Hãy đóng nó rồi thử lại.".into());
        }
    }
    Ok(())
}

/// Chạy lại chính file này bằng quyền quản trị và chờ xong.
fn as_admin(switch: &str) -> Done {
    let own = env::current_exe().map_err(|error| error.to_string())?;
    let (file, switch) = (HSTRING::from(own.as_os_str()), HSTRING::from(switch));
    let mut call = SHELLEXECUTEINFOW {
        cbSize: mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        // File này đang chạy, tức là người dùng đã đồng ý mở: không hỏi "tải từ mạng" thêm lần nữa. Hộp
        // hỏi quyền quản trị vẫn hiện.
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOZONECHECKS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(switch.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: các chuỗi sống tới hết lời gọi; handle đóng lại đúng một lần.
    let code = unsafe {
        if let Err(error) = ShellExecuteExW(&mut call) {
            return Err(if error.code() == ERROR_CANCELLED.to_hresult() {
                "Windows cần bạn bấm Có ở hộp hỏi quyền. Chưa có gì thay đổi.".into()
            } else {
                format!("Không xin được quyền quản trị: {}", explain(error.code()))
            });
        }
        WaitForSingleObject(call.hProcess, INFINITE);
        let mut code = 1;
        let _ = GetExitCodeProcess(call.hProcess, &mut code);
        let _ = CloseHandle(call.hProcess);
        code
    };
    if code != 0 {
        return Err("Không sửa được file trong Program Files.".into());
    }
    Ok(())
}

fn agrees_to_remove() -> bool {
    let dialog = Dialog {
        title: "Gỡ QCfile khỏi máy?",
        text: "Thư mục, ổ đĩa, Win+E lại mở bằng File Explorer. File của bạn không bị đụng tới.",
        buttons: &["Gỡ", "Không"],
        default: 1,
        ..Default::default()
    };
    dialog.show(HWND::default()).0 == Some(0)
}

/// Mục "Cài đặt, gỡ QCfile" trong menu.
pub fn show(ui: Ui) {
    let Some((own, exe)) = env::current_exe().ok().zip(install::exe()) else {
        return;
    };
    let is_here = place::is_same(&own, &exe) && install::installed().is_some();
    if is_here {
        manage(ui, &exe);
    } else {
        offer_install(ui, &own);
    }
}

fn offer_install(ui: Ui, own: &Path) {
    let installed = install::installed();
    let title = match &installed {
        Some((_, old)) => format!("Thay bản {old} đã cài bằng bản {VERSION}?"),
        None => format!("Cài QCfile {VERSION} vào máy?"),
    };
    let keeps = "Chép vào Program Files và thêm vào menu Start. Windows sẽ hỏi quyền một lần.";
    let (plain, replace) = (
        format!("Cài\n{keeps}"),
        "Cài và thay File Explorer\nThêm: thư mục, ổ đĩa, This PC, Thùng rác và Win+E mở bằng QCfile.",
    );
    // Đang thay sẵn thì bản mới cũng thay, không hỏi.
    let buttons = [plain.as_str(), replace, "Không cài"];
    let is_replacing = install::replacing().is_some();
    let buttons = if is_replacing {
        vec![buttons[0], buttons[2]]
    } else {
        buttons.to_vec()
    };
    let text = if is_replacing {
        "QCfile đang thay File Explorer, cài xong vẫn vậy."
    } else {
        "Cửa sổ này sẽ đóng rồi mở lại."
    };
    let dialog = Dialog {
        title: &title,
        text,
        buttons: &buttons,
        ..Default::default()
    };
    let switches: &[&str] = match dialog.show(ui.window).0 {
        Some(0) => &[INSTALL],
        Some(1) if !is_replacing => &[INSTALL, REPLACE],
        _ => return,
    };
    spawn(ui, own, switches);
}

fn manage(ui: Ui, exe: &Path) {
    let is_replacing = install::replacing().is_some();
    let dialog = Dialog {
        title: concat!("QCfile ", env!("CARGO_PKG_VERSION"), " đã cài trên máy"),
        text: "Muốn cập nhật: tải bản mới về rồi mở, app sẽ tự hỏi.",
        buttons: &[
            if is_replacing {
                "Trả về File Explorer\nThư mục, ổ đĩa, This PC, Thùng rác và Win+E mở như cũ."
            } else {
                "Thay File Explorer\nThư mục, ổ đĩa, This PC, Thùng rác và Win+E mở bằng QCfile."
            },
            "Gỡ QCfile\nTrả về File Explorer rồi xóa app khỏi máy.",
            "Đóng",
        ],
        default: 2,
        ..Default::default()
    };
    match dialog.show(ui.window).0 {
        Some(0) => {
            let (done, text) = if is_replacing {
                let done = install::give_back();
                catcher::stop();
                (done, "Thư mục lại mở bằng File Explorer.")
            } else {
                let done = install::replace_explorer(exe);
                launch(&[catcher::SWITCH]);
                (done, "Từ giờ thư mục mở bằng QCfile.")
            };
            match done {
                Ok(()) => info(ui.window, "Xong", text),
                Err(why) => info(ui.window, "Chưa làm được hết", &why),
            }
        }
        Some(1) => spawn(ui, exe, &[REMOVE]),
        _ => {}
    }
}

/// Giao cho tiến trình khác, vì cửa sổ này phải đóng lại.
fn spawn(ui: Ui, exe: &Path, switches: &[&str]) {
    if let Err(error) = Process::new(exe).args(switches).spawn() {
        info(
            ui.window,
            "Không chạy được phần cài đặt",
            &error.to_string(),
        );
    }
}
