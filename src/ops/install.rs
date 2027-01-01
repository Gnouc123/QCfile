//! Cài QCfile vào `Program Files\QCfile`, cập nhật tại chỗ, gỡ, và ghi registry của việc thay File
//! Explorer. Chỉ đụng tới file của chính QCfile.
//!
//! Phần chép vào Program Files cần quyền quản trị nên chạy ở tiến trình riêng (`copy_self`,
//! `remove_self`); registry thì ghi bằng quyền thường, vì là phần của người dùng đang đăng nhập.

use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process, thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, WIN32_ERROR},
        Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile},
            Registry::{
                HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW,
                RegGetValueW, RegSetKeyValueW,
            },
        },
        UI::Shell::{FOLDERID_ProgramFiles, FOLDERID_Programs, IShellLinkW, ShellLink},
    },
    core::{HSTRING, Interface, PCWSTR},
};

use crate::{
    model::setup::{self, NAME, RUN, UNINSTALL, Value},
    win::{explain, explain_io, from_wide, known_folder, plain},
};

const EXE: &str = "qcfile.exe";
/// Bản cũ đang chạy, được đổi tên để nhường chỗ.
const ASIDE: &str = "qcfile-cu-";
const HELD: Duration = Duration::from_secs(5);

pub fn folder() -> Option<PathBuf> {
    Some(known_folder(&FOLDERID_ProgramFiles)?.join(NAME))
}

pub fn exe() -> Option<PathBuf> {
    Some(folder()?.join(EXE))
}

/// Bản đã cài bằng nút cài, và phiên bản của nó.
pub fn installed() -> Option<(PathBuf, String)> {
    let exe = exe()?;
    let version = read(UNINSTALL, Some("DisplayVersion"))?;
    exe.is_file().then_some((exe, version))
}

/// File đang mở thư mục thay File Explorer, nếu là QCfile.
pub fn replacing() -> Option<PathBuf> {
    setup::exe_of(&read(&setup::open_command(), None)?)
}

fn read(key: &str, name: Option<&str>) -> Option<String> {
    let name = name.map(HSTRING::from);
    let mut text = [0u16; 2048];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: các chuỗi sống tới hết lời gọi; bộ đệm và cỡ của nó là biến cục bộ.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            name.as_ref()
                .map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr())),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    read.ok().ok()?;
    Some(from_wide(&text).to_string_lossy().into_owned())
}

type Done = Result<(), String>;

fn checked(result: WIN32_ERROR) -> Done {
    result.ok().map_err(|error| {
        format!(
            "Không ghi được cài đặt của Windows: {}",
            explain(error.code())
        )
    })
}

fn write(value: &Value) -> Done {
    let name = value.name.map(HSTRING::from);
    let text: Vec<u16> = value.text.encode_utf16().chain([0]).collect();
    // SAFETY: các chuỗi sống tới hết lời gọi, cỡ tính theo byte.
    checked(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(&*value.key),
            name.as_ref()
                .map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr())),
            REG_SZ.0,
            Some(text.as_ptr().cast()),
            size_of_val(text.as_slice()) as u32,
        )
    })
}

/// Không có sẵn thì coi như đã xóa.
fn gone(result: WIN32_ERROR) -> Done {
    if result == ERROR_FILE_NOT_FOUND || result == ERROR_PATH_NOT_FOUND {
        return Ok(());
    }
    checked(result)
}

fn forget_key(key: &str) -> Done {
    // SAFETY: chuỗi sống tới hết lời gọi; `key` luôn là khóa của riêng QCfile, không bao giờ rỗng.
    gone(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) })
}

fn forget_value(key: &str, name: Option<&str>) -> Done {
    let name = name.map(HSTRING::from);
    let name = name
        .as_ref()
        .map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr()));
    // SAFETY: chuỗi sống tới hết lời gọi.
    gone(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), name) })
}

fn text_of(exe: &Path) -> Result<&str, String> {
    exe.to_str()
        .ok_or_else(|| "Đường dẫn của QCfile có ký tự hỏng.".into())
}

/// Thư mục, ổ đĩa, This PC, Thùng rác, Win+E mở bằng `exe`. File phải có sẵn: ghi đường dẫn tới file
/// không có thì bấm vào thư mục nào cũng không mở.
pub fn replace_explorer(exe: &Path) -> Done {
    if !exe.is_file() {
        return Err("Không thấy file qcfile.exe đã cài.".into());
    }
    setup::replacing(text_of(exe)?).iter().try_for_each(write)
}

/// Trả mọi thứ về File Explorer. Gặp lỗi vẫn làm hết các dòng còn lại.
pub fn give_back() -> Done {
    let (trees, defaults) = setup::giving_back();
    let mut done = forget_value(RUN, Some(NAME));
    for key in &trees {
        done = done.and(forget_key(key));
    }
    for key in &defaults {
        done = done.and(forget_value(key, None));
    }
    done
}

/// Ghi vào danh sách app của Windows và menu Start. Luồng gọi phải bật COM.
pub fn register(exe: &Path) -> Done {
    let text = text_of(exe)?;
    for (name, text) in [
        ("DisplayName", NAME.to_owned()),
        ("DisplayVersion", env!("CARGO_PKG_VERSION").to_owned()),
        ("DisplayIcon", text.to_owned()),
        ("UninstallString", format!("\"{text}\" --go")),
    ] {
        write(&Value {
            key: UNINSTALL.into(),
            name: Some(name),
            text,
        })?;
    }
    let link = shortcut().ok_or("Không thấy menu Start.")?;
    // SAFETY: COM đã bật; các chuỗi sống tới hết từng lời gọi.
    let made = unsafe {
        CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).and_then(|new: IShellLinkW| {
            new.SetPath(&HSTRING::from(exe.as_os_str()))?;
            new.cast::<IPersistFile>()?
                .Save(&HSTRING::from(link.as_os_str()), true)
        })
    };
    made.map_err(|error| {
        format!(
            "Không tạo được mục trong menu Start: {}",
            explain(error.code())
        )
    })
}

fn shortcut() -> Option<PathBuf> {
    Some(known_folder(&FOLDERID_Programs)?.join("QCfile.lnk"))
}

pub fn unregister() -> Done {
    if let Some(link) = shortcut() {
        let _ = fs::remove_file(link);
    }
    forget_key(UNINSTALL)
}

fn own_exe() -> io::Result<PathBuf> {
    Ok(plain(&fs::canonicalize(env::current_exe()?)?))
}

/// Chép chính file đang chạy vào chỗ cài. Chạy bằng quyền quản trị.
pub fn copy_self() -> Done {
    let result = exe()
        .ok_or_else(|| io::ErrorKind::NotFound.into())
        .and_then(|to| put(&own_exe()?, &to));
    result.map_err(|error| format!("Không chép được vào Program Files: {}", explain_io(&error)))
}

/// Ghi ra file mới, đọc lại để so, rồi mới đổi chỗ. Bản cũ đang chạy thì vẫn đổi tên được, nên không
/// phải tắt gì trước; hỏng giữa chừng thì bản cũ được đặt lại.
pub fn put(from: &Path, to: &Path) -> io::Result<()> {
    // Đọc rồi ghi chứ không chép: bỏ dấu "tải từ mạng", để Windows không hỏi lại ở mỗi lần mở.
    let bytes = fs::read(from)?;
    if fs::read(to).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    let parent = to.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    clean(parent);
    let fresh = to.with_extension("moi");
    let mut file = fs::File::create(&fresh)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    if fs::read(&fresh)? != bytes {
        let _ = fs::remove_file(&fresh);
        return Err(io::Error::other("nội dung ghi ra không giống bản gốc"));
    }
    if to.exists() {
        let aside = parent.join(format!("{ASIDE}{}.exe", process::id()));
        fs::rename(to, &aside)?;
        if let Err(error) = fs::rename(&fresh, to) {
            fs::rename(&aside, to)?;
            return Err(error);
        }
        discard(&aside);
        return Ok(());
    }
    fs::rename(&fresh, to)
}

/// Các bản cũ còn sót, vì lúc trước còn đang chạy.
fn leftovers(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter(|entry| {
            let name = entry.file_name();
            name.to_str().is_some_and(|name| name.starts_with(ASIDE))
        })
        .map(|entry| entry.path())
        .collect()
}

/// Bỏ các bản cũ còn sót, không được thì thôi.
fn clean(folder: &Path) {
    for path in leftovers(folder) {
        let _ = fs::remove_file(path);
    }
}

/// Bỏ hết bản cũ trước khi gỡ. Vừa thoát xong, file còn bị Windows giữ thêm một lúc, nên thử lại; quá
/// lâu thì để Windows xóa ở lần khởi động tới.
fn clean_all(folder: &Path) {
    let start = Instant::now();
    loop {
        clean(folder);
        let left = leftovers(folder);
        if left.is_empty() {
            return;
        }
        if start.elapsed() > HELD {
            return left.iter().for_each(|path| discard(path));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Xóa; đang chạy thì nhờ Windows xóa ở lần khởi động tới (cần quyền quản trị).
fn discard(path: &Path) {
    if fs::remove_file(path).is_err() {
        // SAFETY: chuỗi sống tới hết lời gọi.
        let _ = unsafe {
            MoveFileExW(
                &HSTRING::from(path.as_os_str()),
                None,
                MOVEFILE_DELAY_UNTIL_REBOOT,
            )
        };
    }
}

/// Xóa bản đã cài. Chạy bằng quyền quản trị, có khi bằng chính file sắp xóa.
pub fn remove_self() -> Done {
    let result = (|| {
        let (Some(folder), Some(exe)) = (folder(), exe()) else {
            return Err(io::ErrorKind::NotFound.into());
        };
        if exe.exists() && fs::remove_file(&exe).is_err() {
            // File đang chạy không xóa được nhưng dời đi được, trong cùng một ổ.
            let windows = env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
            let name = format!("{ASIDE}{}.exe", process::id());
            let aside = Path::new(&windows).join("Temp").join(name);
            fs::rename(&exe, &aside)?;
            discard(&aside);
        }
        clean_all(&folder);
        for name in ["Thay Explorer.cmd", "Tra ve Explorer.cmd"] {
            let _ = fs::remove_file(folder.join(name));
        }
        // Còn file lạ thì để nguyên thư mục.
        let _ = fs::remove_dir(&folder);
        Ok(())
    })();
    result.map_err(|error: io::Error| format!("Không xóa được file: {}", explain_io(&error)))
}
