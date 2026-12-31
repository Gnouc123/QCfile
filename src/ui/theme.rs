//! Màu của cửa sổ theo Windows: sáng, tối hoặc tương phản cao. App tự vẽ tab, nút, thanh địa chỉ, đầu
//! cột và dòng trạng thái theo bảng màu ở `style`; phần còn lại Windows vẽ với màu đã đổi.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::{
                BeginPaint, DC_BRUSH, DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
                DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DrawTextW, EndPaint, FillRect, GetDC,
                GetStockObject, HBRUSH, HDC, HGDIOBJ, InvalidateRect, PAINTSTRUCT, RDW_ALLCHILDREN,
                RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow, ReleaseDC, SelectObject,
                SetBkColor, SetBkMode, SetDCBrushColor, SetTextColor, TRANSPARENT,
            },
        },
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::{
                CDDS_ITEMPREPAINT, CDDS_POSTPAINT, CDDS_PREPAINT, CDIS_HOT, CDRF_DODEFAULT,
                CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYPOSTPAINT, CDRF_SKIPDEFAULT, EM_GETRECT,
                HDF_JUSTIFYMASK, HDF_RIGHT, HDF_SORTDOWN, HDF_SORTUP, HDI_FORMAT, HDI_TEXT,
                HDITEMW, HDM_GETITEMCOUNT, HDM_GETITEMRECT, HDM_GETITEMW, HDM_LAYOUT,
                LVM_GETHEADER, LVM_SETBKCOLOR, LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, NM_CUSTOMDRAW,
                NMCUSTOMDRAW, NMHDR, SB_GETTEXTLENGTHW, SB_GETTEXTW, SetWindowTheme,
                TB_GETBUTTONTEXTW, TCHITTESTINFO, TCIF_TEXT, TCITEMW, TCM_GETCURSEL,
                TCM_GETITEMCOUNT, TCM_GETITEMRECT, TCM_GETITEMW, TCM_HITTEST, TVM_SETBKCOLOR,
                TVM_SETTEXTCOLOR, WM_MOUSELEAVE,
            },
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{
                GetClientRect, GetDlgCtrlID, GetParent, IDCANCEL, IDOK, SPI_GETHIGHCONTRAST,
                SystemParametersInfoW, WM_CTLCOLOREDIT, WM_ERASEBKGND, WM_GETFONT, WM_MOUSEMOVE,
                WM_NOTIFY, WM_PAINT,
            },
        },
    },
    core::{BOOL, PCSTR, PCWSTR, PWSTR, w},
};

use super::{
    controls::{ID_FILTER, ID_LIST, ID_STATUS, ID_TABS, Ui, send, text_of},
    crumbs,
    menus::Command,
    parts::{self, Button},
    rows,
    style::{Canvas, Colors, DARK, Fonts, LIGHT, Round, gdi, glyph, paint, scale},
};

/// Lời gợi ý trong ô lọc khi chưa gõ gì.
pub const FILTER_HINT: PCWSTR = w!("Tìm trong thư mục này");

thread_local! {
    static COLORS: Cell<Colors> = const { Cell::new(LIGHT) };
    /// Tab đang được chỉ chuột vào; -1 là không có.
    static HOT_TAB: Cell<isize> = const { Cell::new(-1) };
    static FONTS: RefCell<Rc<Fonts>> = RefCell::new(Rc::new(Fonts::new(96)));
}

/// Bảng màu đang dùng.
pub fn colors() -> Colors {
    COLORS.get()
}

fn is_dark() -> bool {
    colors() == DARK
}

pub fn fonts() -> Rc<Fonts> {
    FONTS.with_borrow(Rc::clone)
}

/// Tạo phông cho cỡ màn hình mới. Trả về bộ cũ, chỉ được bỏ sau khi mọi control đã nhận phông mới.
pub fn replace_fonts(dpi: i32) -> Rc<Fonts> {
    FONTS.replace(Rc::new(Fonts::new(dpi)))
}

/// Bảng màu hợp với cài đặt của Windows lúc này.
fn wanted() -> Colors {
    let mut light = 1u32;
    let mut size = size_of::<u32>() as u32;
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: chuỗi tĩnh; mọi con trỏ là biến cục bộ, cỡ đã điền. Đọc lỗi thì giữ giá trị "sáng".
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        );
        let _ = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&raw mut contrast).cast()),
            Default::default(),
        );
    }
    if contrast.dwFlags.0 & HCF_HIGHCONTRASTON.0 != 0 {
        Colors::high_contrast()
    } else if light == 0 {
        DARK
    } else {
        LIGHT
    }
}

/// Gắn các hàm vẽ rồi chọn màu, trước khi cửa sổ hiện ra.
pub fn start(ui: Ui) {
    for (control, id) in [
        (ui.tabs, ID_TABS),
        (ui.status, ID_STATUS),
        (ui.filter, ID_FILTER),
        (ui.list, ID_LIST),
    ] {
        // SAFETY: control của luồng này; hàm vẽ là hàm tĩnh, không cần dữ liệu kèm theo.
        let _ = unsafe { SetWindowSubclass(control, Some(paint_control), id, 0) };
    }
    // SAFETY: như trên.
    let _ = unsafe { SetWindowSubclass(header(ui.list), Some(size_head), 1, 0) };
    rows::watch(ui.list);
    COLORS.set(wanted());
    if is_dark() {
        apply(ui);
        return;
    }
    // Control mới tạo đã là bản sáng: đặt lại từng cái chỉ làm app mở chậm.
    // SAFETY: control còn sống; tên giao diện là chuỗi tĩnh.
    unsafe {
        let _ = SetWindowTheme(ui.list, w!("Explorer"), None);
        let _ = SetWindowTheme(ui.places, w!("Explorer"), None);
    }
    set_colors(ui);
}

/// Màu menu cho tiến trình chỉ có menu.
pub fn prepare_menus(window: HWND) {
    allow_dark(&[window], wanted() == DARK);
}

/// Windows báo có cài đặt đổi: đổi màu ngay nếu bảng màu khác đi.
pub fn refresh(ui: Ui) {
    let wanted = wanted();
    if COLORS.replace(wanted) != wanted {
        apply(ui);
    }
}

/// Menu chuột phải và thanh cuộn chỉ có bản tối qua ba hàm không có tên của `uxtheme.dll`. Nhiều app
/// dùng chúng từ Windows 10 1903. Máy không có thì bỏ qua: menu sáng, app vẫn chạy.
fn allow_dark(controls: &[HWND], dark: bool) {
    const ALLOW_WINDOW: usize = 133;
    const SET_APP_MODE: usize = 135;
    const FLUSH_MENUS: usize = 136;
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    if !has_dark_menus() {
        return;
    }
    // SAFETY: số thứ tự và kiểu hàm đúng từ bản 18362, đã kiểm ở trên; `uxtheme.dll` được nạp sẵn vì
    // app gọi `SetWindowTheme`.
    unsafe {
        let Ok(library) = GetModuleHandleW(w!("uxtheme.dll")) else {
            return;
        };
        let find =
            |ordinal: usize| GetProcAddress(library, PCSTR(std::ptr::without_provenance(ordinal)));
        let (Some(allow), Some(set_mode), Some(flush)) =
            (find(ALLOW_WINDOW), find(SET_APP_MODE), find(FLUSH_MENUS))
        else {
            return;
        };
        let allow: unsafe extern "system" fn(HWND, u8) -> u8 = std::mem::transmute(allow);
        let set_mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(set_mode);
        let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
        set_mode(if dark { FORCE_DARK } else { FORCE_LIGHT });
        for control in controls {
            allow(*control, dark.into());
        }
        flush();
    }
}

/// Windows 10 1903 (bản 18362) trở lên.
fn has_dark_menus() -> bool {
    let mut text = [0u16; 16];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: chuỗi tĩnh; bộ đệm và cỡ của nó là biến cục bộ.
    let read = unsafe {
        RegGetValueW(
            windows::Win32::System::Registry::HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            w!("CurrentBuildNumber"),
            windows::Win32::System::Registry::RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let build = crate::win::from_wide(&text);
    read.is_ok()
        && build
            .to_string_lossy()
            .parse()
            .is_ok_and(|build: u32| build >= 18362)
}

fn header(list: HWND) -> HWND {
    HWND(send(list, LVM_GETHEADER, 0, 0) as *mut _)
}

/// Màu của danh sách và cột trái, phần Windows tự vẽ.
fn set_colors(ui: Ui) {
    let colors = colors();
    let [text, card, back] = [colors.text, colors.card, colors.back].map(|color| gdi(color).0);
    send(ui.list, LVM_SETBKCOLOR, 0, card as isize);
    send(ui.list, LVM_SETTEXTBKCOLOR, 0, card as isize);
    send(ui.list, LVM_SETTEXTCOLOR, 0, text as isize);
    send(ui.places, TVM_SETBKCOLOR, 0, back as isize);
    send(ui.places, TVM_SETTEXTCOLOR, 0, text as isize);
}

fn apply(ui: Ui) {
    let dark = is_dark();
    allow_dark(
        &[
            ui.window,
            ui.back,
            ui.forward,
            ui.up,
            ui.find,
            ui.menu,
            ui.address,
            ui.filter,
            ui.places,
            ui.list,
            ui.preview,
            header(ui.list),
        ],
        dark,
    );
    let none = PCWSTR::null();
    let pick = |in_dark: PCWSTR, in_light: PCWSTR| if dark { in_dark } else { in_light };
    let explorer = pick(w!("DarkMode_Explorer"), w!("Explorer"));
    let button = pick(w!("DarkMode_Explorer"), none);
    let input = pick(w!("DarkMode_CFD"), none);
    // SAFETY: mọi control còn sống, cùng luồng; tên giao diện là chuỗi tĩnh.
    unsafe {
        let title = BOOL::from(dark);
        let _ = DwmSetWindowAttribute(
            ui.window,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const title).cast(),
            size_of::<BOOL>() as u32,
        );
        for (control, name) in [
            (ui.back, button),
            (ui.forward, button),
            (ui.up, button),
            (ui.find, button),
            (ui.menu, button),
            (ui.preview, explorer),
            (ui.address, input),
            (ui.filter, input),
            (ui.places, explorer),
            (ui.list, explorer),
            (header(ui.list), pick(w!("DarkMode_ItemsView"), none)),
        ] {
            let _ = SetWindowTheme(control, name, None);
        }
        set_colors(ui);
        let _ = RedrawWindow(
            Some(ui.window),
            None,
            None,
            RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
        );
    }
}

/// Màu chữ và nền của một control, trả lời cho WM_CTLCOLOR... Trả về chổi tô nền.
pub fn color(dc: WPARAM, text: u32, back: u32) -> isize {
    let dc = HDC(dc.0 as *mut _);
    // SAFETY: DC do thông điệp WM_CTLCOLOR... đưa, còn dùng được tới khi xử lý xong.
    unsafe {
        SetTextColor(dc, gdi(text));
        SetBkColor(dc, gdi(back));
        SetDCBrushColor(dc, gdi(back));
        GetStockObject(DC_BRUSH).0 as isize
    }
}
/// Control nằm trên nền cửa sổ, gồm ô tìm và ô gõ đường dẫn.
pub fn window_color(dc: WPARAM) -> isize {
    color(dc, colors().text, colors().back)
}
/// Control nằm trong vùng nội dung, gồm ô đổi tên tại chỗ.
pub fn content_color(dc: WPARAM) -> isize {
    color(dc, colors().text, colors().card)
}

/// Màu của vùng nội dung: chữ chính, chữ phụ và nền.
pub fn content_colors() -> [COLORREF; 3] {
    let colors = colors();
    [colors.text, colors.dim, colors.card].map(gdi)
}

/// Màu cho một cửa sổ riêng của app, ví dụ bảng đổi tên. Gọi lại được khi đổi sáng, tối.
pub fn dress(window: HWND, buttons: &[HWND], inputs: &[HWND], list: HWND) {
    let dark = is_dark();
    allow_dark(&[&[window, list], buttons, inputs].concat(), dark);
    let [text, _, back] = content_colors();
    let pick = |in_dark: PCWSTR, in_light: PCWSTR| if dark { in_dark } else { in_light };
    // SAFETY: mọi control còn sống, cùng luồng; tên giao diện là chuỗi tĩnh; hàm vẽ là hàm tĩnh.
    unsafe {
        let title = BOOL::from(dark);
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const title).cast(),
            size_of::<BOOL>() as u32,
        );
        for button in buttons {
            let _ = SetWindowTheme(*button, pick(w!("DarkMode_Explorer"), PCWSTR::null()), None);
        }
        for input in inputs {
            let _ = SetWindowTheme(*input, pick(w!("DarkMode_CFD"), PCWSTR::null()), None);
        }
        let _ = SetWindowTheme(list, pick(w!("DarkMode_Explorer"), w!("Explorer")), None);
        let _ = SetWindowSubclass(list, Some(paint_control), ID_LIST, 0);
        let _ = SetWindowSubclass(header(list), Some(size_head), 1, 0);
    }
    send(list, LVM_SETBKCOLOR, 0, back.0 as isize);
    send(list, LVM_SETTEXTBKCOLOR, 0, back.0 as isize);
    send(list, LVM_SETTEXTCOLOR, 0, text.0 as isize);
}

pub fn fill(dc: HDC, area: &RECT, color: COLORREF) {
    // SAFETY: `dc` đang được vẽ; chổi có sẵn của Windows, không phải xóa.
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, area, HBRUSH(GetStockObject(DC_BRUSH).0));
    }
}

fn client(window: HWND) -> RECT {
    let mut area = RECT::default();
    // SAFETY: `area` là biến cục bộ.
    let _ = unsafe { GetClientRect(window, &mut area) };
    area
}

pub fn erase(window: HWND, dc: WPARAM) {
    fill(HDC(dc.0 as *mut _), &client(window), gdi(colors().back));
}

pub fn write(dc: HDC, text: &[u16], mut area: RECT, color: COLORREF, format: DRAW_TEXT_FORMAT) {
    let end = text
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(text.len());
    let mut text = text[..end].to_vec();
    if text.is_empty() {
        return;
    }
    // SAFETY: `dc` đang được vẽ; chuỗi và khung là biến cục bộ. Không có cờ nào khiến hàm ghi dài thêm.
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            &mut text,
            &mut area,
            format | DT_SINGLELINE | DT_VCENTER,
        );
    }
}

fn string(text: &[u16]) -> String {
    crate::win::from_wide(text).to_string_lossy().into_owned()
}

/// Tự vẽ dãy thư mục trên thanh địa chỉ. `None` là tin khác.
pub fn draw_crumbs(header: &NMHDR, lparam: LPARAM) -> Option<isize> {
    if header.code != NM_CUSTOMDRAW {
        return None;
    }
    // SAFETY: NM_CUSTOMDRAW luôn đi với một cấu trúc bắt đầu bằng NMCUSTOMDRAW.
    let info = unsafe { &*(lparam.0 as *const NMCUSTOMDRAW) };
    let colors = colors();
    match info.dwDrawStage {
        CDDS_PREPAINT => {
            fill(info.hdc, &client(header.hwndFrom), gdi(colors.card));
            Some(CDRF_NOTIFYITEMDRAW as isize)
        }
        CDDS_ITEMPREPAINT => {
            let id = info.dwItemSpec;
            // Hỏi độ dài trước: tên thư mục có thể dài.
            let length = send(header.hwndFrom, TB_GETBUTTONTEXTW, id, 0).max(0) as usize;
            let mut text = vec![0u16; length + 1];
            send(
                header.hwndFrom,
                TB_GETBUTTONTEXTW,
                id,
                text.as_mut_ptr() as isize,
            );
            let hot = info.uItemState.0 & CDIS_HOT.0 != 0;
            // Nút thấp hơn thanh: lấy cả chiều cao để chữ ngang hàng với các nút bên cạnh.
            let bar = client(header.hwndFrom);
            let mut area = info.rc;
            (area.top, area.bottom) = (bar.top, bar.bottom);
            let text = string(&text);
            let fonts = fonts();
            let px = |value| scale(value, fonts.dpi);
            // SAFETY: DC đang dùng để vẽ nút này.
            unsafe {
                paint(info.hdc, area, colors.card, |canvas| {
                    if hot {
                        canvas.round(area, px(6), Round::All, colors.hover);
                    }
                    area.left += px(4);
                    if let Some(name) = text.strip_suffix(crumbs::ARROW) {
                        let arrow = RECT {
                            left: area.right - px(crumbs::ARROW_WIDTH),
                            ..area
                        };
                        canvas.glyph(glyph::RIGHT, arrow, fonts.symbol_small, colors.dim);
                        area.right = arrow.left;
                        canvas.text(name, area, fonts.normal, colors.dim, DT_LEFT);
                    } else {
                        let format = DT_LEFT | DT_END_ELLIPSIS;
                        canvas.text(&text, area, fonts.strong, colors.text, format);
                    }
                });
            }
            Some(CDRF_SKIPDEFAULT as isize)
        }
        _ => Some(CDRF_DODEFAULT as isize),
    }
}

/// Đứng trước thủ tục của đầu cột, để đặt chiều cao.
extern "system" fn size_head(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: chuyển nguyên thông điệp cho thủ tục gốc; HDM_LAYOUT đi với HDLAYOUT.
    unsafe {
        let result = DefSubclassProc(window, message, wparam, lparam);
        if message == HDM_LAYOUT {
            parts::set_head_height(lparam, scale(parts::HEAD_HEIGHT, fonts().dpi));
        }
        result
    }
}

/// Đứng trước thủ tục của tab, dòng trạng thái và danh sách để vẽ theo bảng màu.
extern "system" fn paint_control(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: chuyển nguyên thông điệp cho thủ tục gốc; con trỏ trong `lparam` đúng kiểu theo từng
    // thông điệp và chỉ dùng trong lúc xử lý.
    unsafe {
        match message {
            WM_MOUSEMOVE | WM_MOUSELEAVE if id == ID_TABS => {
                let mut hot = -1;
                if message == WM_MOUSEMOVE {
                    parts::watch_leave(window);
                    let mut info = TCHITTESTINFO {
                        pt: POINT {
                            x: i32::from(lparam.0 as i16),
                            y: i32::from((lparam.0 >> 16) as i16),
                        },
                        ..Default::default()
                    };
                    hot = send(window, TCM_HITTEST, 0, &raw mut info as isize);
                }
                if HOT_TAB.replace(hot) != hot {
                    let _ = InvalidateRect(Some(window), None, false);
                }
                DefSubclassProc(window, message, wparam, lparam)
            }
            WM_PAINT if id == ID_FILTER => {
                let result = DefSubclassProc(window, message, wparam, lparam);
                draw_hint(window);
                result
            }
            WM_PAINT if id != ID_LIST => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut paint);
                if id == ID_TABS {
                    draw_tabs(window, dc);
                } else {
                    draw_status(window, dc);
                }
                let _ = EndPaint(window, &paint);
                LRESULT(0)
            }
            WM_ERASEBKGND if matches!(id, ID_TABS | ID_STATUS) => LRESULT(1),
            // Ô đổi tên tại chỗ.
            WM_CTLCOLOREDIT if id == ID_LIST => LRESULT(content_color(wparam)),
            WM_NOTIFY if id == ID_LIST && (*(lparam.0 as *const NMHDR)).code == NM_CUSTOMDRAW => {
                let info = &*(lparam.0 as *const NMCUSTOMDRAW);
                match info.dwDrawStage {
                    CDDS_PREPAINT => LRESULT((CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize),
                    CDDS_POSTPAINT => {
                        // Phần trống bên phải cột cuối. Windows vẽ chỗ này sau cùng, nên app vẽ sau nó.
                        let header = info.hdr.hwndFrom;
                        let count = send(header, HDM_GETITEMCOUNT, 0, 0);
                        let mut last = RECT::default();
                        let index = count.max(1) as usize - 1;
                        send(header, HDM_GETITEMRECT, index, &raw mut last as isize);
                        let mut rest = client(header);
                        rest.left = last.right;
                        let (colors, dpi) = (colors(), fonts().dpi);
                        paint(info.hdc, rest, colors.card, |canvas| {
                            parts::head_line(canvas, rest, &colors, dpi);
                        });
                        LRESULT(CDRF_DODEFAULT as isize)
                    }
                    CDDS_ITEMPREPAINT => {
                        draw_heading(info);
                        LRESULT(CDRF_SKIPDEFAULT as isize)
                    }
                    _ => LRESULT(CDRF_DODEFAULT as isize),
                }
            }
            _ => DefSubclassProc(window, message, wparam, lparam),
        }
    }
}

/// Một ô ở đầu cột, kèm mũi tên của cột đang sắp xếp.
fn draw_heading(info: &NMCUSTOMDRAW) {
    let mut text = [0u16; 64];
    let mut item = HDITEMW {
        mask: HDI_TEXT | HDI_FORMAT,
        pszText: PWSTR(text.as_mut_ptr()),
        cchTextMax: text.len() as i32,
        ..Default::default()
    };
    let window = info.hdr.hwndFrom;
    send(
        window,
        HDM_GETITEMW,
        info.dwItemSpec,
        &raw mut item as isize,
    );
    let mut label = string(&text);
    if item.fmt.0 & HDF_SORTUP.0 != 0 {
        label += " ↑";
    } else if item.fmt.0 & HDF_SORTDOWN.0 != 0 {
        label += " ↓";
    }
    let is_number = item.fmt.0 & HDF_JUSTIFYMASK.0 == HDF_RIGHT.0;
    // SAFETY: `info` là của ô đang vẽ; hai hàm kia chỉ đọc.
    unsafe {
        // Danh sách ở hộp Đổi tên hàng loạt do Windows vẽ dòng, chữ cách mép 6.
        let list = GetParent(window).unwrap_or_default();
        let is_main = GetDlgCtrlID(list) == ID_LIST as i32;
        let margin = if is_main { 10 } else { 6 };
        parts::head(info, &label, is_number, margin, (&colors(), &fonts()));
    }
}

/// Tự vẽ nút trên thanh nút và ở hộp Đổi tên hàng loạt. `None` là tin khác.
pub fn draw_button(header: &NMHDR, lparam: LPARAM) -> Option<isize> {
    if header.code != NM_CUSTOMDRAW {
        return None;
    }
    // SAFETY: NM_CUSTOMDRAW luôn đi với một cấu trúc bắt đầu bằng NMCUSTOMDRAW.
    let info = unsafe { &*(lparam.0 as *const NMCUSTOMDRAW) };
    if info.dwDrawStage != CDDS_PREPAINT {
        return Some(CDRF_DODEFAULT as isize);
    }
    let label = text_of(header.hwndFrom);
    let (colors, fonts) = (colors(), fonts());
    let dialog = match header.idFrom as i32 {
        id if id == IDOK.0 => Some(Button::Primary),
        id if id == IDCANCEL.0 => Some(Button::Bordered),
        _ => None,
    };
    if let Some(kind) = dialog {
        // SAFETY: `info` là của nút đang vẽ.
        unsafe { parts::button(info, &label, None, kind, colors.back, (&colors, &fonts)) };
        return Some(CDRF_SKIPDEFAULT as isize);
    }
    // Ba nút đi lại chỉ hiện ký hiệu; tên thật để trình đọc màn hình đọc.
    let (text, code) = match header.idFrom {
        id if id == Command::Back.id() => ("", glyph::BACK),
        id if id == Command::Forward.id() => ("", glyph::FORWARD),
        id if id == Command::Up.id() => ("", glyph::UP),
        id if id == Command::FindMenu.id() => (&*label, glyph::FILTER),
        _ => (&*label, glyph::MENU),
    };
    let look = (&colors, &*fonts);
    // SAFETY: `info` là của nút đang vẽ.
    unsafe { parts::button(info, text, Some(code), Button::Flat, colors.card, look) };
    Some(CDRF_SKIPDEFAULT as isize)
}

/// Chữ trong ô lọc đổi: vẽ lại để lời gợi ý hiện ra hay mất đi.
pub fn hint_changed(ui: Ui) {
    // SAFETY: control còn sống.
    let _ = unsafe { InvalidateRect(Some(ui.filter), None, true) };
}

/// Windows vẽ lời gợi ý màu xám đậm, khó đọc trên nền tối, nên app tự vẽ.
fn draw_hint(window: HWND) {
    if !text_of(window).is_empty() {
        return;
    }
    let mut area = RECT::default();
    send(window, EM_GETRECT, 0, &raw mut area as isize);
    let font = send(window, WM_GETFONT, 0, 0);
    // SAFETY: DC trả lại ngay sau khi vẽ; phông do control giữ.
    unsafe {
        let dc = GetDC(Some(window));
        let old = SelectObject(dc, HGDIOBJ(font as *mut _));
        write(
            dc,
            FILTER_HINT.as_wide(),
            area,
            gdi(colors().dim),
            DT_LEFT | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        ReleaseDC(Some(window), dc);
    }
}

fn draw_tabs(window: HWND, dc: HDC) {
    let all = client(window);
    let (colors, fonts) = (colors(), fonts());
    let selected = send(window, TCM_GETCURSEL, 0, 0);
    let draw = |canvas: &Canvas| {
        let count = send(window, TCM_GETITEMCOUNT, 0, 0);
        for index in 0..count {
            let mut area = RECT::default();
            let mut text = [0u16; 128];
            let mut item = TCITEMW {
                mask: TCIF_TEXT,
                pszText: PWSTR(text.as_mut_ptr()),
                cchTextMax: text.len() as i32,
                ..Default::default()
            };
            send(
                window,
                TCM_GETITEMRECT,
                index as usize,
                &raw mut area as isize,
            );
            send(window, TCM_GETITEMW, index as usize, &raw mut item as isize);
            // Khoảng hở giữa hai tab.
            area.right -= scale(3, fonts.dpi);
            let radius = scale(7, fonts.dpi);
            let (font, ink) = if index == selected {
                canvas.round(area, radius, Round::Top, colors.card);
                (fonts.strong, colors.text)
            } else {
                if index == HOT_TAB.get() {
                    canvas.round(area, radius, Round::Top, colors.hover);
                }
                (fonts.normal, colors.dim)
            };
            if index == count - 1 {
                canvas.glyph(glyph::ADD, area, fonts.symbol_small, ink);
                continue;
            }
            let format = DT_CENTER | DT_END_ELLIPSIS;
            canvas.text(&string(&text), area, font, ink, format);
        }
    };
    // SAFETY: DC của lần vẽ này.
    unsafe { paint(dc, all, colors.back, draw) };
}

fn draw_status(window: HWND, dc: HDC) {
    let (colors, fonts) = (colors(), fonts());
    let all = client(window);
    let px = |value| scale(value, fonts.dpi);
    let middle = all.right / 3;
    let draw = |canvas: &Canvas| {
        for (part, left, right) in [(0, px(14), middle - px(8)), (1, middle, all.right - px(14))] {
            // Dòng trạng thái có thể chứa tên thư mục, nên chừa đủ chỗ cho đường dẫn dài.
            let length = send(window, SB_GETTEXTLENGTHW, part, 0) & 0xFFFF;
            let mut text = vec![0u16; length as usize + 1];
            send(window, SB_GETTEXTW, part, text.as_mut_ptr() as isize);
            let area = RECT { left, right, ..all };
            let format = DT_LEFT | DT_END_ELLIPSIS;
            canvas.text(&string(&text), area, fonts.small, colors.dim, format);
        }
    };
    // SAFETY: DC của lần vẽ này.
    unsafe { paint(dc, all, colors.back, draw) };
}
