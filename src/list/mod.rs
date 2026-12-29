//! Đọc thư mục và theo dõi thay đổi. Chỉ đọc.

pub mod bin;
pub mod content;
pub mod details;
pub mod filter;
pub mod search;
pub mod tree;
pub mod watch;

use std::{ffi::OsString, path::Path};

use windows::{
    Win32::{
        Foundation::{ERROR_NO_MORE_FILES, FILETIME, HANDLE},
        Storage::FileSystem::{
            FIND_FIRST_EX_FLAGS, FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic,
            FindExSearchNameMatch, FindFirstFileExW, FindNextFileW, WIN32_FIND_DATAW,
        },
    },
    core::{HSTRING, Result},
};

use crate::{
    model::entry::Entry,
    win::{from_wide, verbatim},
};

struct Search(HANDLE);

impl Drop for Search {
    fn drop(&mut self) {
        // SAFETY: handle do FindFirstFileExW mở, đóng đúng một lần.
        let _ = unsafe { FindClose(self.0) };
    }
}

/// Mục đầu tiên khớp `pattern`.
fn first(
    pattern: &Path,
    flags: FIND_FIRST_EX_FLAGS,
    found: &mut WIN32_FIND_DATAW,
) -> Result<Search> {
    // SAFETY: `found` có đúng kiểu mà `FindExInfoBasic` ghi vào.
    let search = unsafe {
        FindFirstFileExW(
            &HSTRING::from(pattern.as_os_str()),
            FindExInfoBasic,
            std::ptr::from_mut(found).cast(),
            FindExSearchNameMatch,
            None,
            flags,
        )
    }?;
    Ok(Search(search))
}

fn entry(name: OsString, found: &WIN32_FIND_DATAW) -> Entry {
    let time = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Entry::new(
        name,
        found.dwFileAttributes,
        u64::from(found.nFileSizeHigh) << 32 | u64::from(found.nFileSizeLow),
        time(found.ftCreationTime),
        time(found.ftLastWriteTime),
    )
}

/// Một mục đã biết đường dẫn, đọc theo đúng cách của `read` nên mọi số giống nhau. `None` là không còn
/// hoặc không xem được. Tên không được có dấu `*` hay `?`.
pub fn read_one(path: &Path) -> Option<Entry> {
    let mut found = WIN32_FIND_DATAW::default();
    first(&verbatim(path), FIND_FIRST_EX_FLAGS(0), &mut found).ok()?;
    Some(entry(from_wide(&found.cFileName), &found))
}

/// Mọi mục trong thư mục. Cỡ và ngày lấy ngay từ kết quả, không mở từng file.
pub fn read(folder: &Path) -> Result<Vec<Entry>> {
    let mut found = WIN32_FIND_DATAW::default();
    let pattern = verbatim(folder).join("*");
    let search = first(&pattern, FIND_FIRST_EX_LARGE_FETCH, &mut found)?;
    let mut entries = Vec::new();
    loop {
        let name = from_wide(&found.cFileName);
        if name != "." && name != ".." {
            entries.push(entry(name, &found));
        }
        // SAFETY: `search` còn mở và `found` là biến cục bộ.
        if let Err(error) = unsafe { FindNextFileW(search.0, &mut found) } {
            return if error.code() == ERROR_NO_MORE_FILES.to_hresult() {
                Ok(entries)
            } else {
                Err(error)
            };
        }
    }
}
