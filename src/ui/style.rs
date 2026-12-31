//! Màu, chữ và cách vẽ chung của giao diện. Kích thước ghi ở 96 DPI.

use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::core::{PCWSTR, w};

/// Bảng màu, viết `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    /// Nền cửa sổ, cột trái, dòng trạng thái.
    pub back: u32,
    /// Nền khung nội dung, thanh nút, tab đang mở.
    pub card: u32,
    pub text: u32,
    pub dim: u32,
    pub disabled: u32,
    pub line: u32,
    /// Viền của nút viền.
    pub rim: u32,
    /// Chuột đang chỉ vào, và đang bấm xuống.
    pub hover: u32,
    pub pressed: u32,
    pub selected: u32,
    pub selected_hover: u32,
    /// Đang chọn nhưng danh sách không nhận phím.
    pub selected_idle: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_pressed: u32,
    pub on_accent: u32,
    pub warn: u32,
    /// Màu mọi chữ và ký hiệu trên nền đang chọn. Chỉ có ở chế độ tương phản cao.
    pub on_selected: Option<u32>,
    /// Nền của dải chế độ thử, chữ trên đó là `warn`.
    pub banner: u32,
}

impl Colors {
    /// Màu của Windows cho chế độ tương phản cao. Không có màu khi chuột chỉ vào để tô.
    pub fn high_contrast() -> Self {
        let color = |index: SYS_COLOR_INDEX| {
            // SAFETY: hàm chỉ nhận một số.
            let color = unsafe { GetSysColor(index) };
            gdi(color).0
        };
        let [back, text, disabled, selected, on_selected] = [
            COLOR_WINDOW,
            COLOR_WINDOWTEXT,
            COLOR_GRAYTEXT,
            COLOR_HIGHLIGHT,
            COLOR_HIGHLIGHTTEXT,
        ]
        .map(color);
        Self {
            back,
            card: back,
            text,
            dim: text,
            disabled,
            line: text,
            rim: text,
            hover: back,
            pressed: back,
            selected,
            selected_hover: selected,
            selected_idle: selected,
            accent: selected,
            accent_hover: selected,
            accent_pressed: selected,
            on_accent: on_selected,
            warn: text,
            banner: back,
            on_selected: Some(on_selected),
        }
    }

    /// Màu `ink` khi nằm trên dòng này.
    pub fn ink(&self, ink: u32, is_selected: bool) -> u32 {
        self.on_selected.filter(|_| is_selected).unwrap_or(ink)
    }
}

pub const LIGHT: Colors = Colors {
    back: 0xF1F3F6,
    card: 0xFFFFFF,
    text: 0x1C2024,
    dim: 0x5C646E,
    disabled: 0x9AA2AB,
    line: 0xE1E5EA,
    rim: 0xAEB6C0,
    hover: 0xE6EBF1,
    pressed: 0xD8DFE7,
    selected: 0xDCE9F8,
    selected_hover: 0xD2E3F6,
    selected_idle: 0xE4E8ED,
    accent: 0x1763B6,
    accent_hover: 0x1B70CC,
    accent_pressed: 0x124F92,
    on_accent: 0xFFFFFF,
    warn: 0x8A4B00,
    banner: 0xFFF4D6,
    on_selected: None,
};

pub const DARK: Colors = Colors {
    back: 0x1E2125,
    card: 0x282C31,
    text: 0xF1F3F5,
    dim: 0xA9B1BB,
    disabled: 0x6B737C,
    line: 0x383D44,
    rim: 0x454B53,
    hover: 0x343A41,
    pressed: 0x3F464E,
    selected: 0x2B4562,
    selected_hover: 0x25405C,
    selected_idle: 0x3A4048,
    accent: 0x6FB2F5,
    accent_hover: 0x86BFF8,
    accent_pressed: 0x5A9BDC,
    on_accent: 0x0C1A28,
    warn: 0xF2BE6A,
    banner: 0x3F3520,
    on_selected: None,
};

/// Đổi `0xRRGGBB` sang kiểu của GDI.
pub const fn gdi(color: u32) -> COLORREF {
    COLORREF((color & 0xFF) << 16 | color & 0xFF00 | color >> 16)
}

/// Làm tròn tới điểm gần nhất, để 125% và 150% không bị hụt.
pub const fn scale(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

/// Trộn `over` lên `under`; `alpha` từ 0 đến 255.
pub fn mix(under: u32, over: u32, alpha: u32) -> u32 {
    let part = |shift: u32| {
        let (under, over) = (under >> shift & 0xFF, over >> shift & 0xFF);
        ((under * (255 - alpha) + over * alpha + 127) / 255) << shift
    };
    part(16) | part(8) | part(0)
}

/// Góc nào được bo.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Round {
    All,
    /// Tab: chỉ hai góc trên.
    Top,
}

/// Phần của điểm ảnh nằm trong ô bo góc, từ 0 đến 255.
fn covered(area: &RECT, radius: i32, round: Round, x: i32, y: i32) -> u32 {
    if x < area.left || x >= area.right || y < area.top || y >= area.bottom {
        return 0;
    }
    let near_x = x < area.left + radius || x >= area.right - radius;
    let near_y = y < area.top + radius || (round == Round::All && y >= area.bottom - radius);
    if !near_x || !near_y {
        return 255;
    }
    let middle = |at: i32, low: i32, high: i32| {
        let center = if at < low + radius {
            low + radius
        } else {
            high - radius
        };
        (at as f32 + 0.5) - center as f32
    };
    let far = middle(x, area.left, area.right).hypot(middle(y, area.top, area.bottom));
    ((radius as f32 + 0.5 - far).clamp(0.0, 1.0) * 255.0).round() as u32
}

/// Tô ô bo góc lên mảng điểm ảnh rộng `width`.
pub fn cover(pixels: &mut [u32], width: i32, area: &RECT, radius: i32, round: Round, color: u32) {
    let height = pixels.len() as i32 / width.max(1);
    let (left, right) = (area.left.max(0), area.right.min(width));
    if left >= right {
        return;
    }
    for y in area.top.max(0)..area.bottom.min(height) {
        let line = &mut pixels[(y * width) as usize..][..width as usize];
        let is_corner = y < area.top + radius || (round == Round::All && y >= area.bottom - radius);
        // Phần giữa tô thẳng; chỉ hai đầu của hàng có góc mới phải tính.
        let (from, to) = match is_corner {
            true => (
                (area.left + radius).clamp(left, right),
                (area.right - radius).clamp(left, right),
            ),
            false => (left, right),
        };
        if from < to {
            line[from as usize..to as usize].fill(color);
        }
        for x in (left..from).chain(to.max(from)..right) {
            let pixel = &mut line[x as usize];
            *pixel = mix(
                *pixel & 0xFF_FFFF,
                color,
                covered(area, radius, round, x, y),
            );
        }
    }
}

/// Ảnh đệm của một lần vẽ. Vẽ xong là trả lại, để lúc rảnh app không giữ thêm bộ nhớ.
struct Sheet {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pixels: *mut u32,
    width: i32,
    height: i32,
}

impl Sheet {
    fn new(width: i32, height: i32) -> Option<Self> {
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        // Chiều cao âm: hàng trên cùng đứng trước.
        (info.bmiHeader.biWidth, info.bmiHeader.biHeight) = (width, -height);
        (info.bmiHeader.biPlanes, info.bmiHeader.biBitCount) = (1, 32);
        let mut pixels = std::ptr::null_mut();
        // SAFETY: `info` mô tả đúng ảnh 32 bit; mọi đối tượng được trả lại trong `drop`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let Ok(bitmap) =
                CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0)
            else {
                let _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, bitmap.into());
            SetBkMode(dc, TRANSPARENT);
            Some(Self {
                dc,
                bitmap,
                old,
                pixels: pixels.cast(),
                width,
                height,
            })
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        // SAFETY: các đối tượng do `new` tạo, trả lại đúng một lần.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Chỗ vẽ một phần cửa sổ. Tọa độ giống tọa độ của `target`, nên gọi như vẽ thẳng lên màn hình.
pub struct Canvas<'a> {
    sheet: &'a Sheet,
    area: RECT,
}

/// Vẽ `area` vào ảnh đệm, nền `back`, rồi chép một lần lên `target`: không nháy.
///
/// # Safety
/// `target` phải còn dùng được trong lúc gọi.
pub unsafe fn paint(target: HDC, area: RECT, back: u32, draw: impl FnOnce(&Canvas)) {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    if width <= 0 || height <= 0 {
        return;
    }
    let Some(sheet) = Sheet::new(width, height) else {
        return;
    };
    let canvas = Canvas {
        sheet: &sheet,
        area,
    };
    canvas.fill(area, back);
    draw(&canvas);
    // SAFETY: hai DC còn dùng được; vùng chép nằm trong ảnh đệm.
    unsafe {
        let _ = BitBlt(
            target,
            area.left,
            area.top,
            width,
            height,
            Some(sheet.dc),
            0,
            0,
            SRCCOPY,
        );
    }
}

impl Canvas<'_> {
    pub fn dc(&self) -> HDC {
        self.sheet.dc
    }

    /// Đổi sang tọa độ của ảnh đệm.
    pub fn inside(&self, area: RECT) -> RECT {
        RECT {
            left: area.left - self.area.left,
            top: area.top - self.area.top,
            right: area.right - self.area.left,
            bottom: area.bottom - self.area.top,
        }
    }

    pub fn fill(&self, area: RECT, color: u32) {
        // SAFETY: DC của ảnh đệm còn sống; DC_BRUSH là cọ có sẵn của Windows.
        unsafe {
            SetDCBrushColor(self.dc(), gdi(color));
            FillRect(
                self.dc(),
                &self.inside(area),
                HBRUSH(GetStockObject(DC_BRUSH).0),
            );
        }
    }

    /// Ô bo góc, mép mịn. Phần nằm ngoài vùng đang vẽ bị cắt, nên vẽ từng ô của một dòng vẫn liền.
    pub fn round(&self, area: RECT, radius: i32, round: Round, color: u32) {
        let sheet = self.sheet;
        // SAFETY: GdiFlush để các lệnh vẽ trước đã xong; vùng nhớ dài đúng `width * height`.
        let pixels = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(sheet.pixels, (sheet.width * sheet.height) as usize)
        };
        cover(
            pixels,
            sheet.width,
            &self.inside(area),
            radius,
            round,
            color,
        );
    }

    /// Ô bo góc có viền một điểm.
    pub fn bordered(&self, area: RECT, radius: i32, rim: u32, inside: u32, thickness: i32) {
        self.round(area, radius, Round::All, rim);
        let inner = RECT {
            left: area.left + thickness,
            top: area.top + thickness,
            right: area.right - thickness,
            bottom: area.bottom - thickness,
        };
        self.round(inner, radius - thickness, Round::All, inside);
    }

    pub fn text(&self, text: &str, area: RECT, font: HFONT, color: u32, format: DRAW_TEXT_FORMAT) {
        let mut units: Vec<u16> = text.encode_utf16().collect();
        self.units(&mut units, area, font, color, format);
    }

    /// Chữ của nút có phím tắt Alt, ví dụ `&Tệp`. Chỉ gạch chân khi `has_line`.
    pub fn label(&self, text: &str, area: RECT, font: HFONT, color: u32, has_line: bool) {
        let mut units: Vec<u16> = text.encode_utf16().collect();
        // DrawTextW đọc ký tự cuối kể cả khi chuỗi rỗng, nên chuỗi rỗng làm app tắt ngang.
        if units.is_empty() {
            return;
        }
        let mut area = self.inside(area);
        let line = if has_line {
            DRAW_TEXT_FORMAT(0)
        } else {
            DT_HIDEPREFIX
        };
        // SAFETY: DC và phông còn sống; chữ và khung là biến cục bộ.
        unsafe {
            let old = SelectObject(self.dc(), font.into());
            SetTextColor(self.dc(), gdi(color));
            DrawTextW(
                self.dc(),
                &mut units,
                &mut area,
                line | DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
            SelectObject(self.dc(), old);
        }
    }

    /// Ký hiệu trong Segoe MDL2 Assets, canh giữa ô.
    pub fn glyph(&self, code: u16, area: RECT, font: HFONT, color: u32) {
        self.units(&mut [code], area, font, color, DT_CENTER);
    }

    fn units(
        &self,
        units: &mut [u16],
        area: RECT,
        font: HFONT,
        color: u32,
        format: DRAW_TEXT_FORMAT,
    ) {
        if units.is_empty() || area.left >= area.right {
            return;
        }
        let mut area = self.inside(area);
        // SAFETY: DC và phông còn sống; chữ và khung là biến cục bộ.
        unsafe {
            let old = SelectObject(self.dc(), font.into());
            SetTextColor(self.dc(), gdi(color));
            DrawTextW(
                self.dc(),
                units,
                &mut area,
                format | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
            SelectObject(self.dc(), old);
        }
    }
}

/// Phông theo cỡ ở 96 DPI. Bên gọi phải tự hủy bằng `DeleteObject`.
fn font(name: PCWSTR, size: i32, weight: i32, quality: FONT_QUALITY, dpi: i32) -> HFONT {
    // SAFETY: tên phông là chuỗi tĩnh.
    unsafe {
        CreateFontW(
            -scale(size, dpi),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            quality,
            0,
            name,
        )
    }
}

fn line_height(font: HFONT) -> i32 {
    let mut size = TEXTMETRICW::default();
    // SAFETY: DC tạm hủy ngay sau khi đo; `size` là biến cục bộ.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, font.into());
        let _ = GetTextMetricsW(dc, &mut size);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
    }
    size.tmHeight
}

/// Bề rộng của một đoạn chữ.
pub fn text_width(font: HFONT, text: &str) -> i32 {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    // SAFETY: như `line_height`.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, font.into());
        let _ = GetTextExtentPoint32W(dc, &units, &mut size);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
    }
    size.cx
}

/// Mã các ký hiệu trong Segoe MDL2 Assets.
pub mod glyph {
    pub const BACK: u16 = 0xE72B;
    pub const FORWARD: u16 = 0xE72A;
    pub const UP: u16 = 0xE74A;
    pub const ADD: u16 = 0xE710;
    pub const SEARCH: u16 = 0xE721;
    pub const FILTER: u16 = 0xE71C;
    pub const MENU: u16 = 0xE700;
    pub const RIGHT: u16 = 0xE76C;
    pub const DOWN: u16 = 0xE70D;
    pub const FOLDER: u16 = 0xE8B7;
    pub const DESKTOP: u16 = 0xE7F4;
    pub const DOWNLOAD: u16 = 0xE896;
    pub const DOCUMENT: u16 = 0xE8A5;
    pub const PICTURE: u16 = 0xE8B9;
    pub const MUSIC: u16 = 0xEC4F;
    pub const MUSIC_OLD: u16 = 0xE8D6;
    pub const VIDEO: u16 = 0xE714;
    pub const DRIVE: u16 = 0xEDA2;
    pub const BIN: u16 = 0xE74D;
}

/// Bộ phông của một cửa sổ. Tạo lại khi đổi DPI.
pub struct Fonts {
    pub dpi: i32,
    /// Chữ thường, 13.
    pub normal: HFONT,
    pub strong: HFONT,
    /// Chữ phụ, 12.
    pub small: HFONT,
    pub small_strong: HFONT,
    /// Ký hiệu 16, 14 (kính lúp trong ô tìm) và 10.
    pub symbol: HFONT,
    pub symbol_medium: HFONT,
    pub symbol_small: HFONT,
    /// Chiều cao một dòng chữ thường, tính theo điểm ảnh.
    pub line: i32,
}

impl Fonts {
    pub fn new(dpi: i32) -> Self {
        const SEMIBOLD: i32 = 600;
        let text = |size, weight| font(w!("Segoe UI"), size, weight, CLEARTYPE_QUALITY, dpi);
        // ClearType làm ký hiệu mảnh bị viền màu.
        let symbol = |size| font(w!("Segoe MDL2 Assets"), size, 400, ANTIALIASED_QUALITY, dpi);
        let normal = text(13, 400);
        Self {
            dpi,
            normal,
            strong: text(13, SEMIBOLD),
            small: text(12, 400),
            small_strong: text(12, SEMIBOLD),
            symbol: symbol(16),
            symbol_medium: symbol(14),
            symbol_small: symbol(10),
            line: line_height(normal),
        }
    }
}

impl Fonts {
    /// Phông ký hiệu có hình cho mã này không.
    pub fn has(&self, code: u16) -> bool {
        let mut found = 0;
        // SAFETY: các biến cục bộ; DC tạm hủy ngay sau khi hỏi.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, self.symbol.into());
            let flags = GGI_MARK_NONEXISTING_GLYPHS;
            GetGlyphIndicesW(dc, PCWSTR(&code), 1, &mut found, flags);
            SelectObject(dc, old);
            let _ = DeleteDC(dc);
        }
        found != 0xFFFF
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        let all = [
            self.normal,
            self.strong,
            self.small,
            self.small_strong,
            self.symbol,
            self.symbol_medium,
            self.symbol_small,
        ];
        for font in all {
            // SAFETY: phông do `new` tạo; mọi control đã nhận phông khác.
            let _ = unsafe { DeleteObject(font.into()) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: RECT = RECT {
        left: 0,
        top: 0,
        right: 20,
        bottom: 12,
    };

    #[test]
    fn goc_trong_suot_giua_dac() {
        assert_eq!(covered(&BOX, 6, Round::All, 0, 0), 0);
        assert_eq!(covered(&BOX, 6, Round::All, 10, 6), 255);
        assert!((1..255).contains(&covered(&BOX, 6, Round::All, 1, 2)));
    }

    #[test]
    fn bon_goc_doi_xung() {
        for y in 0..12 {
            for x in 0..20 {
                let here = covered(&BOX, 6, Round::All, x, y);
                assert_eq!(here, covered(&BOX, 6, Round::All, 19 - x, y));
                assert_eq!(here, covered(&BOX, 6, Round::All, x, 11 - y));
            }
        }
    }

    #[test]
    fn tab_chi_bo_hai_goc_tren() {
        assert_eq!(covered(&BOX, 6, Round::Top, 0, 0), 0);
        assert_eq!(covered(&BOX, 6, Round::Top, 0, 11), 255);
    }

    #[test]
    fn ve_tung_phan_giong_ve_ca_o() {
        let mut whole = vec![0xFFFFFF; 20 * 12];
        cover(&mut whole, 20, &BOX, 6, Round::All, 0x1763B6);
        let mut left = vec![0xFFFFFF; 10 * 12];
        cover(&mut left, 10, &BOX, 6, Round::All, 0x1763B6);
        for y in 0..12 {
            assert_eq!(whole[y * 20..y * 20 + 10], left[y * 10..y * 10 + 10]);
        }
    }

    #[test]
    fn doi_mau_va_kich_thuoc() {
        assert_eq!(gdi(0x1763B6).0, 0xB66317);
        assert_eq!(
            [scale(26, 96), scale(26, 120), scale(26, 144)],
            [26, 33, 39]
        );
        assert_eq!([mix(0, 0xFFFFFF, 0), mix(0, 0xFFFFFF, 255)], [0, 0xFFFFFF]);
    }

    /// Ký hiệu nào cũng phải có trong phông của Windows, nếu không thì hiện thành ô vuông.
    #[test]
    fn phong_co_du_ky_hieu() {
        use glyph::*;
        let fonts = Fonts::new(96);
        for code in [
            BACK, FORWARD, UP, ADD, SEARCH, FILTER, MENU, RIGHT, DOWN, FOLDER, DOWNLOAD, DOCUMENT,
            PICTURE, MUSIC_OLD, VIDEO, BIN,
        ] {
            assert!(fonts.has(code), "thiếu ký hiệu {code:04X}");
        }
        // Mã không có hình thì phải biết là không có, để còn dùng ký hiệu dự phòng.
        assert!(!fonts.has(0xF8F0));
    }

    /// Nút chỉ có ký hiệu gửi chuỗi rỗng: phải vẽ được mà không tắt ngang.
    #[test]
    fn ve_chu_rong() {
        let fonts = Fonts::new(96);
        // SAFETY: DC tạm, hủy ngay sau khi vẽ.
        unsafe {
            let dc = CreateCompatibleDC(None);
            paint(dc, BOX, 0, |canvas| {
                canvas.label("", BOX, fonts.normal, 0, false);
                canvas.text("", BOX, fonts.normal, 0, DT_CENTER);
            });
            let _ = DeleteDC(dc);
        }
    }

    /// Chữ thường phải đọc được trên mọi nền: tương phản ít nhất 4,5.
    #[test]
    fn chu_du_tuong_phan() {
        let light = |color: u32| {
            let part = |shift: u32| {
                let value = f64::from(color >> shift & 0xFF) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
        };
        let contrast = |a: u32, b: u32| {
            let (a, b) = (light(a), light(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for c in [LIGHT, DARK] {
            let mut pairs = vec![
                (c.on_accent, c.accent),
                (c.on_accent, c.accent_hover),
                (c.on_accent, c.accent_pressed),
                (c.accent, c.card),
                (c.warn, c.banner),
            ];
            for back in [
                c.back,
                c.card,
                c.hover,
                c.selected,
                c.selected_hover,
                c.selected_idle,
            ] {
                pairs.extend([(c.text, back), (c.dim, back)]);
            }
            for (ink, back) in pairs {
                let found = contrast(ink, back);
                assert!(found >= 4.5, "{ink:06X} trên {back:06X}: {found:.2}");
            }
        }
    }
}
