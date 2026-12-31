//! Phần nền do cửa sổ chính tự vẽ: thanh nút, ô tìm, ô gõ đường dẫn.
//!
//! `Ui::layout` ghi chỗ của từng phần vào đây. Vẽ thì đọc lại, không hỏi `APP`: Windows có thể xin vẽ
//! ngay trong lúc `APP` đang được mượn.

use std::cell::Cell;

use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{BeginPaint, EndPaint, ExcludeClipRect, InvalidateRect, PAINTSTRUCT, PtInRect},
    UI::{
        Input::KeyboardAndMouse::GetFocus,
        WindowsAndMessaging::{GetClientRect, IsWindowVisible},
    },
};

use super::{
    style::{Canvas, Round, gdi, glyph, paint, scale},
    theme,
};

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Frame {
    /// Thanh nút, gồm cả vạch dưới.
    pub bar: RECT,
    /// Ô bo góc quanh ô tìm và ô gõ đường dẫn.
    pub search: RECT,
    pub address: RECT,
    /// Hai ô gõ nằm trong đó.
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
        theme::fill(dc, &all, gdi(colors.back));
        let _ = EndPaint(window, &info);
    }
}
