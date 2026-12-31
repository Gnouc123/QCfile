//! Vẽ dòng tiêu đề của nhóm trong danh sách.

use windows::Win32::{
    Foundation::{LPARAM, RECT},
    Graphics::Gdi::{
        DT_CALCRECT, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DrawTextW, HGDIOBJ, SelectObject,
    },
    UI::Controls::{
        CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW, CDRF_SKIPDEFAULT,
        LVIR_BOUNDS, LVM_GETITEMRECT, NMLVCUSTOMDRAW,
    },
};

use super::{
    controls::{Ui, send},
    list,
    style::gdi,
    theme,
};

/// Trả lời cho Windows ở từng bước vẽ danh sách.
pub fn draw(ui: Ui, lparam: LPARAM) -> Option<isize> {
    // SAFETY: NM_CUSTOMDRAW của danh sách luôn đi với NMLVCUSTOMDRAW.
    let info = unsafe { &(*(lparam.0 as *const NMLVCUSTOMDRAW)).nmcd };
    let answer = match info.dwDrawStage {
        CDDS_PREPAINT if list::has_headings() => CDRF_NOTIFYITEMDRAW,
        CDDS_ITEMPREPAINT => match list::heading(info.dwItemSpec) {
            Some(text) => {
                let mut area = RECT {
                    left: LVIR_BOUNDS as i32,
                    ..Default::default()
                };
                let row = info.dwItemSpec;
                send(ui.list, LVM_GETITEMRECT, row, &raw mut area as isize);
                paint(ui, info.hdc, area, &text);
                CDRF_SKIPDEFAULT
            }
            None => CDRF_DODEFAULT,
        },
        _ => CDRF_DODEFAULT,
    };
    Some(answer as isize)
}

fn paint(ui: Ui, dc: windows::Win32::Graphics::Gdi::HDC, area: RECT, text: &str) {
    let colors = theme::colors();
    theme::fill(dc, &area, gdi(colors.card));
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut place = RECT {
        left: area.left + ui.scale(6),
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
