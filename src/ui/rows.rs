//! Vẽ từng dòng của danh sách: nền bo góc, icon, chữ, tiêu đề nhóm; và dòng đang được chỉ chuột vào.
//! Dạng lưới vẫn để Windows vẽ.

use std::cell::{Cell, RefCell};

use windows::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        DT_CALCRECT, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DrawTextW, HDC, HGDIOBJ, InvalidateRect,
        SelectObject,
    },
    UI::{
        Controls::{
            CDDS_ITEMPREPAINT, CDDS_POSTPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW,
            CDRF_NOTIFYPOSTPAINT, CDRF_SKIPDEFAULT, CLR_NONE, HDM_GETITEMCOUNT, HDM_GETITEMRECT,
            HDN_DIVIDERDBLCLICKW, HIMAGELIST, ILC_COLOR32, ILD_BLEND50, ILD_TRANSPARENT,
            IMAGE_LIST_DRAW_STYLE, ImageList_Create, ImageList_Destroy, ImageList_DrawEx,
            ImageList_GetIconSize, LVHITTESTINFO, LVIR_BOUNDS, LVIS_FOCUSED, LVIS_SELECTED,
            LVM_APPROXIMATEVIEWRECT, LVM_GETCOLUMNWIDTH, LVM_GETHEADER, LVM_GETITEMCOUNT,
            LVM_GETITEMRECT, LVM_GETITEMSTATE, LVM_HITTEST, LVM_SETCOLUMNWIDTH, LVM_SETIMAGELIST,
            LVSIL_SMALL, NMHDR, NMHEADERW, NMLVCUSTOMDRAW, WM_MOUSELEAVE,
        },
        Input::KeyboardAndMouse::GetFocus,
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{GetClientRect, IsChild, WM_MOUSEMOVE, WM_NOTIFY},
    },
};

use super::{
    columns,
    controls::{Ui, send},
    icons, list,
    parts::{self, State},
    style::{gdi, scale},
    theme, thumbs,
};
use crate::model::settings::IconSize;

/// Danh sách hình trống. Windows lấy chiều cao dòng và chỗ của ô đổi tên từ cỡ hình; icon thật app tự vẽ.
struct Blank(HIMAGELIST);

impl Drop for Blank {
    fn drop(&mut self) {
        // SAFETY: danh sách do app tạo, bỏ khi ListView đã nhận danh sách khác.
        let _ = unsafe { ImageList_Destroy(Some(self.0)) };
    }
}

thread_local! {
    static BLANK: RefCell<Option<Blank>> = const { RefCell::new(None) };
    static SIZE: Cell<IconSize> = const { Cell::new(IconSize::Small) };
    /// Icon thật của cỡ đang dùng; danh sách chung của Windows, không phải hủy.
    static IMAGES: Cell<HIMAGELIST> = const { Cell::new(HIMAGELIST(0)) };
    /// Dòng đang được chỉ chuột vào.
    static HOT: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Cạnh của icon và chiều cao dòng.
const fn measures(size: IconSize) -> (i32, i32) {
    match size {
        IconSize::Medium => (32, 44),
        IconSize::Large => (48, 60),
        _ => (16, 26),
    }
}

/// Chiều cao một dòng lúc này, hỏi được cả khi danh sách trống.
fn height(list: HWND) -> i32 {
    let total = |rows: usize| (send(list, LVM_APPROXIMATEVIEWRECT, rows, -1) >> 16) as i32 & 0xFFFF;
    total(2) - total(1)
}

/// Đặt chiều cao dòng theo cỡ icon.
pub fn set_size(ui: Ui, size: IconSize) {
    SIZE.set(size);
    IMAGES.set(icons::list_of(size));
    let (icon, tall) = measures(size);
    // Ô đổi tên bắt đầu sau hình 4 điểm.
    let (wide, wanted) = (ui.scale(parts::text_start(icon) - 4), ui.scale(tall));
    let mut try_height = wanted;
    for _ in 0..2 {
        // SAFETY: danh sách trống, `Blank` tự hủy.
        let blank = Blank(unsafe { ImageList_Create(wide, try_height, ILC_COLOR32, 0, 1) });
        send(ui.list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, blank.0.0);
        BLANK.set(Some(blank));
        // Windows cộng thêm vài điểm vào chiều cao hình: bớt đi đúng chừng đó.
        let over = height(ui.list) - wanted;
        if over <= 0 || over >= wanted {
            break;
        }
        try_height -= over;
    }
}

/// Khung của một dòng, kéo ra tới mép phải danh sách.
fn place(list: HWND, row: usize) -> Option<RECT> {
    let mut area = RECT {
        left: LVIR_BOUNDS as i32,
        ..Default::default()
    };
    if send(list, LVM_GETITEMRECT, row, &raw mut area as isize) == 0 {
        return None;
    }
    if !thumbs::is_open() {
        let mut all = RECT::default();
        // SAFETY: `all` là biến cục bộ.
        let _ = unsafe { GetClientRect(list, &mut all) };
        area.right = area.right.max(all.right);
    }
    Some(area)
}

/// Vẽ lại cả dòng. Windows chỉ tự vẽ lại tới mép cột cuối.
pub fn repaint(list: HWND, row: usize) {
    if let Some(area) = place(list, row) {
        // SAFETY: control còn sống; `area` là biến cục bộ.
        let _ = unsafe { InvalidateRect(Some(list), Some(&area), false) };
    }
}

pub fn repaint_all(list: HWND) {
    // SAFETY: control còn sống.
    let _ = unsafe { InvalidateRect(Some(list), None, false) };
}

/// Theo dõi chuột trong danh sách chính.
pub fn watch(list: HWND) {
    // SAFETY: control của luồng này; hàm tĩnh, không cần dữ liệu kèm theo.
    let _ = unsafe { SetWindowSubclass(list, Some(follow), 1, 0) };
}

fn set_hot(list: HWND, row: Option<usize>) {
    let old = HOT.replace(row);
    if old != row {
        for row in [old, row].into_iter().flatten() {
            repaint(list, row);
        }
    }
}

extern "system" fn follow(
    list: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == WM_MOUSEMOVE && !thumbs::is_open() {
        parts::watch_leave(list);
        let mut info = LVHITTESTINFO {
            pt: POINT {
                x: i32::from(lparam.0 as i16),
                y: i32::from((lparam.0 >> 16) as i16),
            },
            ..Default::default()
        };
        let row = send(list, LVM_HITTEST, 0, &raw mut info as isize);
        set_hot(list, usize::try_from(row).ok());
    } else if message == WM_MOUSELEAVE {
        set_hot(list, None);
    }
    // SAFETY: chuyển nguyên thông điệp cho thủ tục gốc.
    let result = unsafe { DefSubclassProc(list, message, wparam, lparam) };
    if message == WM_NOTIFY {
        // SAFETY: WM_NOTIFY luôn đi với NMHDR; tin của đầu cột đi với NMHEADERW.
        let column = unsafe {
            ((*(lparam.0 as *const NMHDR)).code == HDN_DIVIDERDBLCLICKW)
                .then(|| (*(lparam.0 as *const NMHEADERW)).iItem as usize)
        };
        if let Some(column) = column {
            // Bấm đúp vạch cột: Windows tính cho vừa chữ, nhưng dòng của app chừa hai đầu rộng hơn.
            let wide = send(list, LVM_GETCOLUMNWIDTH, column, 0);
            let more = scale(10, theme::fonts().dpi) as isize;
            send(list, LVM_SETCOLUMNWIDTH, column, wide + more);
        }
    }
    result
}

/// Trả lời cho Windows ở từng bước vẽ danh sách.
pub fn draw(ui: Ui, lparam: LPARAM) -> Option<isize> {
    // SAFETY: NM_CUSTOMDRAW của danh sách luôn đi với NMLVCUSTOMDRAW.
    let info = unsafe { &(*(lparam.0 as *const NMLVCUSTOMDRAW)).nmcd };
    let answer = match info.dwDrawStage {
        CDDS_PREPAINT if !thumbs::is_open() => CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT,
        CDDS_POSTPAINT if !thumbs::is_open() => {
            hide_lines(ui, info.hdc);
            CDRF_DODEFAULT
        }
        CDDS_ITEMPREPAINT => {
            let row = info.dwItemSpec;
            if let Some(area) = place(ui.list, row) {
                match list::heading(row) {
                    Some(text) => draw_heading(ui, info.hdc, area, &text),
                    None => draw_row(ui, info.hdc, area, row),
                }
            }
            CDRF_SKIPDEFAULT
        }
        _ => CDRF_DODEFAULT,
    };
    Some(answer as isize)
}

/// Windows kẻ vạch giữa các cột ở phần trống dưới dòng cuối: tô mất. Chỉ tô đúng chỗ có vạch, để không
/// xóa khung chọn đang kéo.
fn hide_lines(ui: Ui, dc: HDC) {
    let mut all = RECT::default();
    // SAFETY: `all` là biến cục bộ.
    let _ = unsafe { GetClientRect(ui.list, &mut all) };
    let header = HWND(send(ui.list, LVM_GETHEADER, 0, 0) as *mut _);
    let count = send(ui.list, LVM_GETITEMCOUNT, 0, 0) as usize;
    let last = count.checked_sub(1).and_then(|row| place(ui.list, row));
    let (left, top) = match last {
        Some(area) => (area.left, area.bottom),
        None => (0, scale(parts::HEAD_HEIGHT, theme::fonts().dpi)),
    };
    if top >= all.bottom {
        return;
    }
    for column in 0..send(header, HDM_GETITEMCOUNT, 0, 0) as usize {
        let mut area = RECT::default();
        send(header, HDM_GETITEMRECT, column, &raw mut area as isize);
        let edge = left + area.right;
        let line = RECT {
            left: edge - 2,
            top,
            right: edge + 1,
            bottom: all.bottom,
        };
        theme::fill(dc, &line, gdi(theme::colors().card));
    }
}

fn draw_row(ui: Ui, dc: HDC, area: RECT, row: usize) {
    let columns = columns::shown();
    let Some(found) = list::row(row, &columns) else {
        return;
    };
    let cells: Vec<parts::Cell> = columns
        .iter()
        .zip(&found.cells)
        .enumerate()
        .map(|(index, (column, text))| parts::Cell {
            text,
            width: send(ui.list, LVM_GETCOLUMNWIDTH, index, 0) as i32,
            is_number: column.is_number(),
        })
        .collect();
    let both = LVIS_SELECTED.0 | LVIS_FOCUSED.0;
    let flags = send(ui.list, LVM_GETITEMSTATE, row, both as isize) as u32;
    let is_selected = flags & LVIS_SELECTED.0 != 0;
    // Đang gõ tên mới thì con trỏ gõ nằm ở ô bên trong danh sách.
    // SAFETY: các hàm chỉ đọc trạng thái cửa sổ.
    let is_active = unsafe {
        let focus = GetFocus();
        focus == ui.list || IsChild(ui.list, focus).as_bool()
    };
    let state = State {
        is_selected: is_selected || found.is_drop,
        is_hot: HOT.get() == Some(row),
        is_active: is_active || found.is_drop,
        has_ring: flags & LVIS_FOCUSED.0 != 0 && !is_selected,
    };
    let (colors, fonts) = (theme::colors(), theme::fonts());
    let size = SIZE.get();
    let icon = |dc: HDC, area: RECT| {
        let blend = if found.is_cut { ILD_BLEND50.0 } else { 0 };
        draw_icon(dc, area, IMAGES.get(), found.icon, blend | found.overlay);
    };
    // SAFETY: DC đang dùng để vẽ dòng này.
    unsafe {
        parts::table_row(
            dc,
            area,
            &cells,
            (measures(size).0, icon),
            found.is_cut,
            state,
            (&colors, &fonts),
        );
    }
}

/// Vẽ một icon của Windows vào giữa ô.
pub fn draw_icon(dc: HDC, area: RECT, images: HIMAGELIST, index: i32, style: u32) {
    let (mut wide, mut high) = (0, 0);
    // SAFETY: danh sách hình chung của Windows; DC còn dùng được trong lúc vẽ.
    unsafe {
        let _ = ImageList_GetIconSize(images, Some(&mut wide), Some(&mut high));
        let _ = ImageList_DrawEx(
            images,
            index,
            dc,
            (area.left + area.right - wide) / 2,
            (area.top + area.bottom - high) / 2,
            0,
            0,
            COLORREF(CLR_NONE as u32),
            COLORREF(CLR_NONE as u32),
            IMAGE_LIST_DRAW_STYLE(ILD_TRANSPARENT.0 | style),
        );
    }
}

fn draw_heading(ui: Ui, dc: HDC, area: RECT, text: &str) {
    let colors = theme::colors();
    theme::fill(dc, &area, gdi(colors.card));
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut place = RECT {
        left: area.left + ui.scale(10),
        ..area
    };
    let font = theme::fonts().strong;
    let mut size = RECT::default();
    // SAFETY: DC đang dùng để vẽ dòng này; phông của app, trả phông cũ sau khi vẽ.
    unsafe {
        let old = SelectObject(dc, HGDIOBJ(font.0));
        DrawTextW(
            dc,
            &mut wide,
            &mut size,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        theme::write(dc, &wide, place, gdi(colors.accent), DT_LEFT | DT_NOPREFIX);
        SelectObject(dc, old);
    }
    // Vạch mảnh từ chữ tới hết dòng.
    let middle = (area.top + area.bottom) / 2;
    place.left += size.right + ui.scale(8);
    place.right -= ui.scale(8);
    (place.top, place.bottom) = (middle, middle + 1);
    if place.left < place.right {
        theme::fill(dc, &place, gdi(colors.line));
    }
}
