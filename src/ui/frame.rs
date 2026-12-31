//! Phần nền do cửa sổ chính tự vẽ: thanh nút, ô tìm, ô gõ đường dẫn, khung của danh sách và của phần
//! xem trước.
//!
//! `Ui::layout` ghi chỗ của từng phần vào đây. Vẽ thì đọc lại, không hỏi `APP`: Windows có thể xin vẽ
//! ngay trong lúc `APP` đang được mượn.

use std::cell::Cell;

use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{
        BeginPaint, EndPaint, ExcludeClipRect, HDC, InvalidateRect, PAINTSTRUCT, PtInRect,
    },
    UI::{
        Input::KeyboardAndMouse::GetFocus,
        WindowsAndMessaging::{GetClientRect, IsWindowVisible},
    },
};

use super::{
    style::{Canvas, Colors, Round, gdi, glyph, paint, scale},
    theme,
};

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Frame {
    /// Thanh nút, gồm cả vạch dưới.
    pub bar: RECT,
    /// Ô bo góc quanh ô tìm và ô gõ đường dẫn.
    pub search: RECT,
    pub address: RECT,
    /// Khung bo góc của danh sách và của phần xem trước; phần đang tắt thì rỗng.
    pub cards: [RECT; 2],
    /// Hai ô gõ nằm trong `search` và `address`.
    pub filter: HWND,
    pub typed: HWND,
}

thread_local! {
    static FRAME: Cell<Frame> = Cell::new(Frame::default());
}

/// Ghi chỗ mới; có đổi thì vẽ lại.
pub fn set(window: HWND, frame: Frame) {
    if FRAME.replace(frame) != frame {
        // SAFETY: cửa sổ còn sống.
        let _ = unsafe { InvalidateRect(Some(window), None, false) };
    }
}

/// Ô tìm hoặc ô gõ được hay mất con trỏ gõ, hiện ra hay ẩn đi: vẽ lại viền.
pub fn boxes_changed(window: HWND) {
    let frame = FRAME.get();
    for area in [frame.search, frame.address] {
        // SAFETY: cửa sổ còn sống; `area` là biến cục bộ.
        let _ = unsafe { InvalidateRect(Some(window), Some(&area), false) };
    }
}

/// Điểm nằm trong ô tìm, gồm cả kính lúp.
pub fn is_in_search(at: POINT) -> bool {
    // SAFETY: khung là biến cục bộ.
    unsafe { PtInRect(&FRAME.get().search, at) }.as_bool()
}

/// Trả lời WM_PAINT của cửa sổ chính.
pub fn draw(window: HWND) {
    let frame = FRAME.get();
    let (colors, fonts) = (theme::colors(), theme::fonts());
    let px = |value| scale(value, fonts.dpi);
    // SAFETY: hai hàm chỉ đọc trạng thái cửa sổ.
    let focus = unsafe { GetFocus() };
    let input = |canvas: &Canvas, area: RECT, control: HWND| {
        if focus == control {
            canvas.bordered(area, px(6), colors.accent, colors.back, px(1));
        } else {
            canvas.round(area, px(6), Round::All, colors.back);
        }
    };
    let bar = |canvas: &Canvas| {
        let line = RECT {
            top: frame.bar.bottom - px(1),
            ..frame.bar
        };
        canvas.fill(line, colors.line);
        input(canvas, frame.search, frame.filter);
        let left = frame.search.left + px(9);
        let lens = RECT {
            left,
            right: left + px(14),
            ..frame.search
        };
        canvas.glyph(glyph::SEARCH, lens, fonts.symbol_medium, colors.dim);
        // SAFETY: chỉ đọc trạng thái của control.
        if unsafe { IsWindowVisible(frame.typed) }.as_bool() {
            input(canvas, frame.address, frame.typed);
        }
    };
    let mut info = PAINTSTRUCT::default();
    let mut all = RECT::default();
    // SAFETY: đi cặp BeginPaint và EndPaint trong lúc xử lý WM_PAINT; các biến là cục bộ.
    unsafe {
        let dc = BeginPaint(window, &mut info);
        let _ = GetClientRect(window, &mut all);
        paint(dc, frame.bar, colors.card, bar);
        // Vẽ xong phần nào thì chừa phần đó ra, để không điểm ảnh nào bị tô hai lần và nháy.
        let RECT {
            left,
            top,
            right,
            bottom,
        } = frame.bar;
        ExcludeClipRect(dc, left, top, right, bottom);
        for area in frame.cards {
            if area.left < area.right && area.top < area.bottom {
                card(dc, area, &colors, fonts.dpi);
                ExcludeClipRect(dc, area.left, area.top, area.right, area.bottom);
            }
        }
        theme::fill(dc, &all, gdi(colors.back));
        let _ = EndPaint(window, &info);
    }
}

/// Khung bo góc có viền. Chỉ hai dải trên, dưới cần ảnh đệm; phần giữa tô thẳng cho nhẹ.
fn card(dc: HDC, area: RECT, colors: &Colors, dpi: i32) {
    let (radius, one) = (scale(8, dpi), scale(1, dpi));
    let (top, bottom) = (area.top + radius, area.bottom - radius);
    for band in [
        RECT {
            bottom: top,
            ..area
        },
        RECT {
            top: bottom,
            ..area
        },
    ] {
        // SAFETY: DC của lần vẽ này.
        unsafe {
            paint(dc, band, colors.back, |canvas| {
                canvas.bordered(area, radius, colors.line, colors.card, one);
            });
        }
    }
    let (left, right) = (area.left + one, area.right - one);
    for (from, to, color) in [
        (area.left, left, colors.line),
        (left, right, colors.card),
        (right, area.right, colors.line),
    ] {
        let part = RECT {
            left: from,
            top,
            right: to,
            bottom,
        };
        theme::fill(dc, &part, gdi(color));
    }
}
