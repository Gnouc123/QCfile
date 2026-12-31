//! Thanh địa chỉ dạng dãy thư mục bấm được. Bấm vào chỗ trống thì thành ô gõ đường dẫn.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Gdi::ScreenToClient,
        UI::{
            Controls::{
                BTNS_NOPREFIX, BTNS_SHOWTEXT, I_IMAGENONE, NMHDR, NMMOUSE, TB_ADDBUTTONSW,
                TB_BUTTONCOUNT, TB_BUTTONSTRUCTSIZE, TB_DELETEBUTTON, TB_GETBUTTON, TB_GETITEMRECT,
                TB_HITTEST, TB_SETBITMAPSIZE, TB_SETBUTTONINFOW, TB_SETBUTTONSIZE, TBBUTTON,
                TBBUTTONINFOW, TBIF_SIZE, TBSTATE_ENABLED,
            },
            WindowsAndMessaging::{GetClientRect, PostMessageW, WM_COMMAND},
        },
    },
    core::HSTRING,
};

use super::{
    controls::{Ui, send},
    menus::Command,
    notify::cancel_edit,
    style::{scale, text_width},
    theme, with,
};
use crate::model::place;

/// Mã của nút đầu dãy; các nút sau cộng dần theo cấp thư mục.
const FIRST: usize = 1000;
const DEEPEST: usize = 1000;
/// Đuôi chữ của các cấp trước. `theme::draw_crumbs` vẽ mũi tên thay cho nó.
pub const ARROW: &str = "  ›";
pub const ARROW_WIDTH: i32 = 14;

thread_local! {
    /// Thư mục đang hiện, để xếp lại khi cửa sổ đổi cỡ.
    static FOLDER: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) };
}

pub fn prepare(bar: HWND) {
    send(bar, TB_BUTTONSTRUCTSIZE, size_of::<TBBUTTON>(), 0);
    send(bar, TB_SETBITMAPSIZE, 0, 0);
}

pub fn show(bar: HWND, folder: &Path) {
    let same = FOLDER.with_borrow(|shown| shown == folder);
    if !same {
        FOLDER.set(folder.to_owned());
        fit(bar);
    }
}

/// Các cấp từ This PC tới thư mục đang xem.
fn levels(folder: &Path) -> Vec<PathBuf> {
    let up = |path: &PathBuf| place::parent(path);
    let mut levels: Vec<PathBuf> = std::iter::successors(Some(folder.to_owned()), up).collect();
    levels.reverse();
    levels.truncate(DEEPEST);
    levels
}

/// Đặt lại dãy nút. Không đủ chỗ thì gom các cấp đầu vào nút "…".
pub fn fit(bar: HWND) {
    let levels = levels(&FOLDER.with_borrow(PathBuf::clone));
    let mut area = RECT::default();
    // SAFETY: thanh còn sống; `area` là biến cục bộ.
    let _ = unsafe { GetClientRect(bar, &mut area) };
    send(bar, TB_SETBUTTONSIZE, 0, (area.bottom as isize) << 16);
    for hidden in 0..levels.len() {
        fill(bar, &levels, hidden);
        let count = send(bar, TB_BUTTONCOUNT, 0, 0) as usize;
        let mut last = RECT::default();
        send(
            bar,
            TB_GETITEMRECT,
            count.saturating_sub(1),
            &raw mut last as isize,
        );
        if last.right <= area.right {
            break;
        }
    }
}

fn fill(bar: HWND, levels: &[PathBuf], hidden: usize) {
    while send(bar, TB_DELETEBUTTON, 0, 0) != 0 {}
    let fonts = theme::fonts();
    for (index, level) in levels.iter().enumerate().skip(hidden.saturating_sub(1)) {
        let mut text = if index < hidden {
            "…".to_owned()
        } else {
            place::title(level).trim_end_matches('\\').to_owned()
        };
        // Tự đo: sau khi đổi cỡ màn hình, thanh vẫn đo bằng cỡ cũ và chữ bị cắt.
        let mut width = scale(8, fonts.dpi);
        if index + 1 < levels.len() {
            width += text_width(fonts.normal, &text) + scale(ARROW_WIDTH, fonts.dpi);
            text += ARROW;
        } else {
            width += text_width(fonts.strong, &text);
        }
        let text = HSTRING::from(text);
        let button = TBBUTTON {
            iBitmap: I_IMAGENONE,
            idCommand: (FIRST + index) as i32,
            fsState: TBSTATE_ENABLED as u8,
            fsStyle: (BTNS_SHOWTEXT | BTNS_NOPREFIX) as u8,
            iString: text.as_ptr() as isize,
            ..Default::default()
        };
        // Thanh chép chữ lại ngay trong lời gọi.
        send(bar, TB_ADDBUTTONSW, 1, &raw const button as isize);
        let info = TBBUTTONINFOW {
            cbSize: size_of::<TBBUTTONINFOW>() as u32,
            dwMask: TBIF_SIZE,
            cx: width as u16,
            ..Default::default()
        };
        let id = FIRST + index;
        send(bar, TB_SETBUTTONINFOW, id, &raw const info as isize);
    }
}

pub fn is_crumb(id: usize) -> bool {
    (FIRST..FIRST + DEEPEST).contains(&id)
}

/// Thư mục của nút ở một điểm trên màn hình.
pub fn folder_at(bar: HWND, at: POINT) -> Option<PathBuf> {
    let mut point = at;
    // SAFETY: `point` là biến cục bộ.
    let _ = unsafe { ScreenToClient(bar, &mut point) };
    // Số âm là không trúng nút nào.
    let index = send(bar, TB_HITTEST, 0, &raw mut point as isize);
    let mut button = TBBUTTON::default();
    if index < 0 || send(bar, TB_GETBUTTON, index as usize, &raw mut button as isize) == 0 {
        return None;
    }
    let level = usize::try_from(button.idCommand).ok()?.checked_sub(FIRST)?;
    levels(&FOLDER.with_borrow(PathBuf::clone))
        .into_iter()
        .nth(level)
}

/// Bấm một nút trong dãy.
pub fn clicked(ui: Ui, id: usize) {
    cancel_edit(ui);
    let folder = FOLDER.with_borrow(PathBuf::clone);
    if let Some(path) = levels(&folder).into_iter().nth(id - FIRST) {
        with(|app| {
            app.go(path);
            app.ui.focus_list();
        });
    }
}

/// Bấm vào chỗ trống sau dãy nút: chuyển sang ô gõ.
pub fn clicked_blank(ui: Ui, header: &NMHDR, lparam: LPARAM) {
    // SAFETY: NM_CLICK của thanh công cụ luôn đi với NMMOUSE.
    let item = unsafe { (*(lparam.0 as *const NMMOUSE)).dwItemSpec };
    if header.hwndFrom == ui.crumbs && !is_crumb(item) {
        // Đợi thanh xử lý xong cú bấm rồi mới ẩn nó.
        // SAFETY: gửi tới cửa sổ của luồng này.
        let _ = unsafe {
            PostMessageW(
                Some(ui.window),
                WM_COMMAND,
                WPARAM(Command::FocusAddress.id()),
                LPARAM(0),
            )
        };
    }
}
