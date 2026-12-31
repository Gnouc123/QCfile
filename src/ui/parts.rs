//! Các phần của giao diện, vẽ bằng `style`. Kích thước ghi ở 96 DPI.

use windows::Win32::{
    Foundation::HWND,
    UI::{
        Controls::{
            CDIS_DISABLED, CDIS_FOCUS, CDIS_HOT, CDIS_SELECTED, NMCUSTOMDRAW,
            NMCUSTOMDRAW_DRAW_STATE_FLAGS,
        },
        Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
    },
};

use super::style::{Colors, Fonts, Round, paint, scale};

/// Vẽ nút phẳng trong `NM_CUSTOMDRAW`, bước `CDDS_PREPAINT`. `under` là nền phía sau nút.
///
/// # Safety
/// `info` phải là của nút đang vẽ.
pub unsafe fn button(
    info: &NMCUSTOMDRAW,
    text: &str,
    glyph: Option<u16>,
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
            let back = pick(under, colors.hover, colors.pressed);
            if has_focus {
                canvas.bordered(area, radius, colors.accent, back, one);
            } else if back != under {
                canvas.round(area, radius, Round::All, back);
            }
            let ink = if is_off { colors.disabled } else { colors.text };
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
            canvas.label(text, words, fonts.normal, ink, has_line);
        });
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
