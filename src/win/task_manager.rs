//! Nhờ QCTaskManager chọn sẵn một tiến trình. App đó chỉ chọn dòng, không tự đóng gì.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Registry::{
            HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW,
        },
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW,
                SW_SHOWNORMAL, WM_APP,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use super::{from_wide, holders::Holder};

/// WPARAM là số tiến trình, LPARAM là giờ tạo. Đã thống nhất với QCTaskManager từ bản 1.2; bản cũ
/// hơn nhận tin này thì chỉ đưa cửa sổ lên.
const WM_SHOW: u32 = WM_APP + 4;

pub enum Place {
    /// Cửa sổ đang mở.
    Open(isize),
    /// Đã cài, chưa mở.
    Installed(PathBuf),
}

/// `None`: máy không có QCTaskManager.
pub fn find() -> Option<Place> {
    // SAFETY: tên lớp là chuỗi tĩnh.
    if let Ok(window) = unsafe { FindWindowW(w!("QCTaskManagerMain"), None) } {
        return Some(Place::Open(window.0 as isize));
    }
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: chuỗi tĩnh; bộ đệm và cỡ của nó là biến cục bộ.
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\QCTaskManager"),
            w!("InstallLocation"),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    read.ok().ok()?;
    let exe = Path::new(&from_wide(&text)).join("QCTaskManager.exe");
    (exe.is_absolute() && exe.is_file()).then_some(Place::Installed(exe))
}

pub fn show(place: &Place, holder: &Holder) {
    match place {
        Place::Open(window) => {
            let window = HWND(*window as *mut _);
            let mut process = 0;
            // SAFETY: cửa sổ vừa đóng thì các hàm này chỉ trả về lỗi. Gửi không chờ trả lời, nên
            // QCTaskManager bị treo cũng không làm treo QCfile.
            unsafe {
                GetWindowThreadProcessId(window, Some(&mut process));
                let _ = AllowSetForegroundWindow(process);
                let _ = PostMessageW(
                    Some(window),
                    WM_SHOW,
                    WPARAM(holder.pid as usize),
                    LPARAM(holder.created as isize),
                );
            }
        }
        Place::Installed(exe) => {
            let arguments = HSTRING::from(format!("--xem {} {}", holder.pid, holder.created));
            // SAFETY: các chuỗi sống tới hết lời gọi; COM đã bật trên luồng gọi.
            unsafe {
                ShellExecuteW(
                    None,
                    PCWSTR::null(),
                    &HSTRING::from(exe.as_os_str()),
                    &arguments,
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );
            }
        }
    }
}
