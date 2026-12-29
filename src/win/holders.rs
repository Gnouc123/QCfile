//! App nào đang mở một file, hỏi qua Restart Manager. Chỉ hỏi, không tắt app nào.

use std::path::PathBuf;

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS},
        System::RestartManager::{
            CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
            RmStartSession,
        },
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

use super::from_wide;

/// Tên Windows đưa; app không ghi tên thì lấy tên file chạy của nó.
fn name_of(app: &RM_PROCESS_INFO) -> String {
    let name = from_wide(&app.strAppName)
        .to_string_lossy()
        .trim()
        .to_owned();
    if !name.is_empty() {
        return name;
    }
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: bộ đệm và độ dài là biến cục bộ; handle vừa mở được đóng đúng một lần.
    let read = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            app.Process.dwProcessId,
        )
        .and_then(|process| {
            let read = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(path.as_mut_ptr()),
                &mut length,
            );
            let _ = CloseHandle(process);
            read
        })
    };
    let path = PathBuf::from(from_wide(&path));
    match path.file_name() {
        Some(file) if read.is_ok() => file.to_string_lossy().into_owned(),
        _ => format!("app số {}", app.Process.dwProcessId),
    }
}

struct Session(u32);

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: phiên do `RmStartSession` mở, đóng đúng một lần.
        let _ = unsafe { RmEndSession(self.0) };
    }
}

/// `created` là giờ tạo tiến trình, dạng FILETIME: số `pid` có thể được Windows dùng lại, cặp này thì không.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Holder {
    pub name: String,
    pub pid: u32,
    pub created: u64,
}

/// Các app đang mở, xếp theo tên. Không hỏi được thì trả về rỗng.
pub fn holders(files: &[PathBuf]) -> Vec<Holder> {
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    let mut handle = 0;
    // SAFETY: `key` đủ chỗ theo tài liệu (CCH_RM_SESSION_KEY + 1).
    if unsafe { RmStartSession(&mut handle, None, PWSTR(key.as_mut_ptr())) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let session = Session(handle);
    let names: Vec<HSTRING> = files.iter().map(|f| HSTRING::from(f.as_os_str())).collect();
    let pointers: Vec<PCWSTR> = names.iter().map(|name| PCWSTR(name.as_ptr())).collect();
    // SAFETY: các chuỗi trong `names` sống lâu hơn lời gọi.
    if unsafe { RmRegisterResources(session.0, Some(&pointers), None, None) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let mut found: Vec<RM_PROCESS_INFO> = Vec::new();
    for _ in 0..4 {
        let (mut needed, mut count, mut reason) = (0, found.len() as u32, 0);
        // SAFETY: `count` là đúng số phần tử của `found`.
        let result = unsafe {
            RmGetList(
                session.0,
                &mut needed,
                &mut count,
                Some(found.as_mut_ptr()),
                &mut reason,
            )
        };
        if result == ERROR_SUCCESS {
            found.truncate(count as usize);
            let mut apps: Vec<Holder> = found
                .iter()
                .map(|app| {
                    let created = app.Process.ProcessStartTime;
                    Holder {
                        name: name_of(app),
                        pid: app.Process.dwProcessId,
                        created: u64::from(created.dwHighDateTime) << 32
                            | u64::from(created.dwLowDateTime),
                    }
                })
                .collect();
            apps.sort();
            apps.dedup();
            return apps;
        }
        if result != ERROR_MORE_DATA {
            break;
        }
        found.resize(needed as usize + 2, RM_PROCESS_INFO::default());
    }
    Vec::new()
}
