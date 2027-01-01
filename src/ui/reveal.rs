//! App khác nhờ chọn sẵn một mục: `qcfile.exe --chon "đường dẫn đầy đủ"`. Không cần Explorer.

use std::{
    ffi::{OsStr, OsString},
    fs, io,
    path::{self, Component, Path, PathBuf},
};

use windows::{Win32::Storage::FileSystem::GetLongPathNameW, core::HSTRING};

use super::{App, typed_path};
use crate::{
    model::{entry::Entry, place},
    win::{from_wide, plain, verbatim},
};

pub const SWITCH: &str = "--chon";

/// Nơi phải mở và mục phải chọn ở đó. Mục không nằm ngay trong `folder` là mục không thấy nữa.
pub struct Wanted {
    pub folder: PathBuf,
    pub item: Option<PathBuf>,
}

/// Hỏi ổ đĩa, ổ mạng đã mất có thể trả lời chậm: chỉ gọi khi chưa có cửa sổ.
pub fn read(text: &OsStr) -> Option<Wanted> {
    let typed = typed_path(text);
    if typed.as_os_str().is_empty() {
        return None;
    }
    if let Some(folder) = place::named(&typed.to_string_lossy()) {
        return Some(Wanted { folder, item: None });
    }
    // Đổi `/` thành `\` và bỏ dấu `\` cuối.
    let mut path: PathBuf = plain(&typed).components().collect();
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        path = path::absolute(&path).ok()?;
    }
    let root = path.ancestors().last()?;
    // Hỏi gốc trước: máy mạng đã tắt thì khỏi phải chờ nó ở từng cấp.
    if !exists(root) {
        return Some(Wanted {
            folder: place::COMPUTER.into(),
            item: Some(path),
        });
    }
    if path == root {
        return Some(Wanted {
            folder: path,
            item: None,
        });
    }
    if exists(&path) {
        path = long(&path);
    }
    let folder = path
        .ancestors()
        .skip(1)
        .find(|folder| fs::metadata(verbatim(folder)).is_ok_and(|about| about.is_dir()))?
        .to_owned();
    Some(Wanted {
        folder,
        item: Some(path),
    })
}

/// File bị khóa hay không cho đọc vẫn là còn.
fn exists(path: &Path) -> bool {
    const SHARING_VIOLATION: i32 = 32;
    match fs::symlink_metadata(verbatim(path)) {
        Ok(_) => true,
        Err(error) => {
            error.kind() == io::ErrorKind::PermissionDenied
                || error.raw_os_error() == Some(SHARING_VIOLATION)
        }
    }
}

/// Đổi tên ngắn kiểu `PROGRA~1` thành tên đủ, vì danh sách chỉ có tên đủ.
fn long(path: &Path) -> PathBuf {
    let mut buffer = vec![0u16; 32_768];
    // SAFETY: chuỗi và bộ đệm sống tới hết lời gọi.
    let length = unsafe {
        GetLongPathNameW(
            &HSTRING::from(verbatim(path).as_os_str()),
            Some(&mut buffer),
        )
    } as usize;
    if length == 0 || length >= buffer.len() {
        return path.to_owned();
    }
    plain(Path::new(&from_wide(&buffer)))
}

impl App {
    pub fn show_wanted(&mut self, folder: PathBuf, item: PathBuf) {
        // Đang lọc hay tìm thì mục cần chọn có thể bị che.
        for tab in &mut self.tabs {
            if place::is_same(tab.path(), &folder) {
                tab.clear_filter();
            }
        }
        self.wanted = Some((folder.clone(), item));
        self.show_folder(folder);
        self.ui.focus_list();
    }

    /// Danh sách của `folder` vừa tới: tên cần chọn trong đó, hoặc lý do không chọn được.
    pub fn find_wanted(&mut self, folder: &Path, entries: &[Entry]) -> Option<Found> {
        let (place, item) = self.wanted.take()?;
        if !place::is_same(&place, folder) {
            return None;
        }
        let name = item
            .file_name()
            .filter(|_| item.parent().is_some_and(|at| place::is_same(at, folder)));
        let entry = name.and_then(|name| {
            let lower = name.to_string_lossy().to_lowercase();
            entries.iter().find(|entry| entry.name == name).or_else(|| {
                entries
                    .iter()
                    .find(|entry| entry.name.to_string_lossy().to_lowercase() == lower)
            })
        });
        Some(match entry {
            None => Found::Problem(format!(
                "Không thấy {}. Đây là nơi gần nhất còn mở được.",
                item.display()
            )),
            Some(entry) if entry.is_shown(self.settings.show_hidden) => {
                Found::Name(entry.name.clone())
            }
            Some(entry) if entry.is_protected() => Found::Problem(format!(
                "{} là mục hệ thống bị Windows ẩn nên không hiện ở đây.",
                entry.title()
            )),
            Some(entry) => {
                Found::Problem(format!("{} đang bị ẩn. Bấm Ctrl+H để hiện.", entry.title()))
            }
        })
    }
}

pub enum Found {
    Name(OsString),
    Problem(String),
}
