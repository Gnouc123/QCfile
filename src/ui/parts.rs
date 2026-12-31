//! Các phần của giao diện, vẽ bằng `style`. Kích thước ghi ở 96 DPI.

use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Gdi::{DRAW_TEXT_FORMAT, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, HDC},
    UI::{
        Controls::{
            CDIS_DISABLED, CDIS_FOCUS, CDIS_HOT, CDIS_SELECTED, HDLAYOUT, NMCUSTOMDRAW,
            NMCUSTOMDRAW_DRAW_STATE_FLAGS,
        },
        Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
    },
};

use super::style::{Canvas, Colors, Fonts, Round, glyph, paint, scale};

#[derive(Clone, Copy, PartialEq)]
pub enum Button {
    /// Không nền, trên thanh nút.
    Flat,
    Bordered,
    /// Nút chính của hộp thoại.
    Primary,
}

/// Vẽ nút trong `NM_CUSTOMDRAW`, bước `CDDS_PREPAINT`. `under` là nền phía sau nút.
///
/// # Safety
/// `info` phải là của nút đang vẽ.
pub unsafe fn button(
    info: &NMCUSTOMDRAW,
    text: &str,
    glyph: Option<u16>,
    kind: Button,
    under: u32,
    (colors, fonts): (&Colors, &Fonts),
) {
    let is = |state: NMCUSTOMDRAW_DRAW_STATE_FLAGS| info.uItemState.0 & state.0 != 0;
    let (is_off, is_down) = (is(CDIS_DISABLED), is(CDIS_SELECTED));
    let has_focus = is(CDIS_FOCUS) && !is_off;
    let has_line = is_alt_shown(info);
    let pick = |normal, hover, pressed| match () {
        () if is_off => normal,
        () if is_down => pressed,
        () if is(CDIS_HOT) => hover,
        () => normal,
    };
    let area = info.rc;
    let (radius, one) = (scale(6, fonts.dpi), scale(1, fonts.dpi));
    // SAFETY: DC do thông báo đưa, còn dùng được trong lúc xử lý.
    unsafe {
        paint(info.hdc, area, under, |canvas| {
            let ink = match kind {
                Button::Primary => {
                    let back = if is_off {
                        colors.line
                    } else {
                        pick(colors.accent, colors.accent_hover, colors.accent_pressed)
                    };
                    canvas.round(area, radius, Round::All, back);
                    if has_focus {
                        let ring = inset(area, one);
                        canvas.bordered(ring, radius - one, colors.on_accent, back, one);
                    }
                    colors.on_accent
                }
                Button::Bordered => {
                    let back = pick(colors.card, colors.hover, colors.pressed);
                    let rim = match () {
                        () if is_off => colors.line,
                        () if has_focus => colors.accent,
                        () => colors.rim,
                    };
                    canvas.bordered(area, radius, rim, back, one);
                    colors.text
                }
                Button::Flat => {
                    let back = pick(under, colors.hover, colors.pressed);
                    if has_focus {
                        canvas.bordered(area, radius, colors.accent, back, one);
                    } else if back != under {
                        canvas.round(area, radius, Round::All, back);
                    }
                    colors.text
                }
            };
            let ink = if is_off { colors.disabled } else { ink };
            let font = if kind == Button::Primary {
                fonts.strong
            } else {
                fonts.normal
            };
            let mut words = area;
            if let Some(code) = glyph {
                let mut place = area;
                if !text.is_empty() {
                    place.left += scale(10, fonts.dpi);
                    place.right = place.left + scale(16, fonts.dpi);
                    words.left = place.right;
                }
                canvas.glyph(code, place, fonts.symbol, ink);
            }
            canvas.label(text, words, font, ink, has_line);
        });
    }
}

fn inset(area: RECT, by: i32) -> RECT {
    RECT {
        left: area.left + by,
        top: area.top + by,
        right: area.right - by,
        bottom: area.bottom - by,
    }
}

/// Nhờ Windows báo `WM_MOUSELEAVE`. Gọi trong mỗi `WM_MOUSEMOVE`.
pub fn watch_leave(window: HWND) {
    let mut event = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    // SAFETY: `event` là biến cục bộ, cỡ đã điền.
    let _ = unsafe { TrackMouseEvent(&mut event) };
}

/// Người dùng đã bấm Alt hoặc bật "gạch chân phím tắt" trong Windows.
fn is_alt_shown(info: &NMCUSTOMDRAW) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, UISF_HIDEACCEL, WM_QUERYUISTATE};
    // SAFETY: nút đang gửi thông báo nên còn sống.
    let state = unsafe { SendMessageW(info.hdr.hwndFrom, WM_QUERYUISTATE, None, None) };
    state.0 as u32 & UISF_HIDEACCEL == 0
}

/// Dòng đang ở trạng thái nào.
#[derive(Clone, Copy, Default)]
pub struct State {
    pub is_selected: bool,
    pub is_hot: bool,
    /// Control chứa dòng đang nhận phím.
    pub is_active: bool,
    /// Khung tiêu điểm nằm ở đúng dòng này.
    pub has_ring: bool,
}

impl State {
    fn back(self, colors: &Colors, under: u32) -> u32 {
        match (self.is_selected, self.is_hot, self.is_active) {
            (true, true, _) => colors.selected_hover,
            (true, false, true) => colors.selected,
            (true, false, false) => colors.selected_idle,
            (false, true, _) => colors.hover,
            (false, false, _) => under,
        }
    }
}

/// Nền bo góc của một dòng, kèm khung tiêu điểm.
fn row_back(canvas: &Canvas, area: RECT, state: State, colors: &Colors, under: u32, dpi: i32) {
    let back = state.back(colors, under);
    let radius = scale(6, dpi);
    if state.has_ring && state.is_active {
        canvas.bordered(area, radius, colors.accent, back, scale(1, dpi));
    } else if back != under {
        canvas.round(area, radius, Round::All, back);
    }
}

fn side(is_number: bool) -> DRAW_TEXT_FORMAT {
    DT_END_ELLIPSIS | if is_number { DT_RIGHT } else { DT_LEFT }
}

/// Một ô chữ trong dòng của bảng.
pub struct Cell<'a> {
    pub text: &'a str,
    pub width: i32,
    pub is_number: bool,
}

/// Chỗ của chữ ở cột đầu, tính từ mép trái dòng, khi icon rộng `icon` điểm.
pub const fn text_start(icon: i32) -> i32 {
    icon + 18
}

/// Dòng của bảng. Cột đầu có chữ đậm màu hơn, trừ khi dòng đang bị cắt. `icon` vẽ ảnh rộng `size` điểm
/// vào DC, nằm giữa ô được đưa.
///
/// # Safety
/// `dc` phải còn dùng được.
pub unsafe fn table_row(
    dc: HDC,
    area: RECT,
    cells: &[Cell],
    (size, icon): (i32, impl FnOnce(HDC, RECT)),
    is_cut: bool,
    state: State,
    (colors, fonts): (&Colors, &Fonts),
) {
    let px = |value| scale(value, fonts.dpi);
    // SAFETY: theo điều kiện của hàm.
    unsafe {
        paint(dc, area, colors.card, |canvas| {
            row_back(canvas, area, state, colors, colors.card, fonts.dpi);
            let place = RECT {
                left: area.left + px(10),
                right: area.left + px(10) + px(size),
                ..area
            };
            icon(canvas.dc(), canvas.inside(place));
            let mut left = area.left;
            for (index, cell) in cells.iter().enumerate() {
                let right = left + cell.width;
                let start = if index == 0 { text_start(size) } else { 10 };
                let words = RECT {
                    left: left + px(start),
                    right: right - px(10),
                    ..area
                };
                let is_main = index == 0 && !is_cut;
                let ink = if is_main { colors.text } else { colors.dim };
                let ink = colors.ink(ink, state.is_selected);
                canvas.text(cell.text, words, fonts.normal, ink, side(cell.is_number));
                left = right;
            }
        });
    }
}

/// Chiều cao đầu cột: chữ 29, vạch 1, trống 3.
pub const HEAD_HEIGHT: i32 = 33;

/// Đặt chiều cao đầu cột. Gọi sau khi control đã tự xử lý `HDM_LAYOUT`.
///
/// # Safety
/// `lparam` phải là của thông điệp `HDM_LAYOUT`.
pub unsafe fn set_head_height(lparam: LPARAM, height: i32) {
    // SAFETY: HDM_LAYOUT luôn đi với HDLAYOUT có hai con trỏ còn dùng được.
    unsafe {
        let layout = &*(lparam.0 as *const HDLAYOUT);
        (*layout.pwpos).cy = height;
        (*layout.prc).top = height;
    }
}

/// Một ô ở đầu cột. `margin` là chỗ trống hai đầu chữ.
///
/// # Safety
/// `info` phải là của đầu cột đang vẽ, bước `CDDS_ITEMPREPAINT`.
pub unsafe fn head(
    info: &NMCUSTOMDRAW,
    text: &str,
    is_number: bool,
    margin: i32,
    (colors, fonts): (&Colors, &Fonts),
) {
    let area = info.rc;
    let px = |value| scale(value, fonts.dpi);
    // SAFETY: theo điều kiện của hàm.
    unsafe {
        paint(info.hdc, area, colors.card, |canvas| {
            head_line(canvas, area, colors, fonts.dpi);
            let is_hot = info.uItemState.0 & (CDIS_HOT.0 | CDIS_SELECTED.0) != 0;
            let words = RECT {
                left: area.left + px(margin),
                right: area.right - px(margin),
                bottom: area.bottom - px(4),
                ..area
            };
            let ink = if is_hot { colors.text } else { colors.dim };
            canvas.text(text, words, fonts.small, ink, side(is_number));
        });
    }
}

/// Vạch dưới đầu cột, chạy cả qua phần trống bên phải cột cuối.
pub fn head_line(canvas: &Canvas, area: RECT, colors: &Colors, dpi: i32) {
    let top = area.bottom - scale(4, dpi);
    let line = RECT {
        top,
        bottom: top + scale(1, dpi),
        ..area
    };
    canvas.fill(line, colors.line);
}

/// Một nhánh của cây thư mục. `level` 0 là tiêu đề nhóm.
pub struct Branch<'a> {
    pub text: &'a str,
    pub glyph: Option<u16>,
    pub level: i32,
    pub has_children: bool,
    pub is_open: bool,
    /// Đọc lại bằng `TVM_GETINDENT`: Windows có thể không nhận đúng số đã đặt.
    pub indent: i32,
}

/// Vùng bấm để bung hay thu một nhóm, ở mép phải tiêu đề.
pub const TITLE_ARROW: i32 = 28;

/// `icon` chỉ được gọi khi nhánh không có ký hiệu.
///
/// # Safety
/// `info` phải là của cây đang vẽ, bước `CDDS_ITEMPREPAINT`.
pub unsafe fn branch(
    info: &NMCUSTOMDRAW,
    branch: &Branch,
    icon: impl FnOnce(HDC, RECT),
    state: State,
    (colors, fonts): (&Colors, &Fonts),
) {
    let area = info.rc;
    let px = |value| scale(value, fonts.dpi);
    // SAFETY: theo điều kiện của hàm.
    unsafe {
        paint(info.hdc, area, colors.back, |canvas| {
            let part = |left, right| RECT {
                left: area.left + left,
                right: area.left + right,
                ..area
            };
            let width = area.right - area.left;
            row_back(canvas, area, state, colors, colors.back, fonts.dpi);
            let dim = colors.ink(colors.dim, state.is_selected);
            let arrow = if branch.is_open {
                glyph::DOWN
            } else {
                glyph::RIGHT
            };
            if branch.level == 0 {
                let end = width - px(TITLE_ARROW);
                let words = part(px(6), end);
                canvas.text(branch.text, words, fonts.small_strong, dim, side(false));
                if state.is_hot || !branch.is_open {
                    canvas.glyph(arrow, part(end, width), fonts.symbol_small, dim);
                }
                return;
            }
            let start = branch.level * branch.indent;
            if branch.has_children {
                let place = part(start, start + branch.indent);
                canvas.glyph(arrow, place, fonts.symbol_small, dim);
            }
            let left = start + branch.indent + px(4);
            let place = part(left, left + px(16));
            if let Some(code) = branch.glyph {
                let ink = colors.ink(colors.accent, state.is_selected);
                canvas.glyph(code, place, fonts.symbol, ink);
            } else {
                icon(canvas.dc(), canvas.inside(place));
            }
            let font = if state.is_selected {
                fonts.strong
            } else {
                fonts.normal
            };
            let ink = colors.ink(colors.text, state.is_selected);
            let words = part(left + px(25), width - px(4));
            canvas.text(branch.text, words, font, ink, side(false));
        });
    }
}
