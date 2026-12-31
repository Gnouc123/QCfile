//! Tạo, xếp chỗ và đọc ghi các control của cửa sổ.

use std::path::Path;

use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            GetMonitorInfoW, HFONT, InvalidateRect, MONITOR_DEFAULTTONULL,
            MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
        },
        System::SystemServices::{SS_CENTERIMAGE, SS_ENDELLIPSIS, SS_NOTIFY},
        UI::{
            Controls::{
                CCS_NODIVIDER, CCS_NOPARENTALIGN, CCS_NORESIZE, ICC_BAR_CLASSES,
                ICC_LISTVIEW_CLASSES, ICC_TAB_CLASSES, ICC_TREEVIEW_CLASSES, INITCOMMONCONTROLSEX,
                InitCommonControlsEx, LVM_SETCALLBACKMASK, LVM_SETEXTENDEDLISTVIEWSTYLE,
                LVS_AUTOARRANGE, LVS_EDITLABELS, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT,
                LVS_OWNERDATA, LVS_REPORT, LVS_SHAREIMAGELISTS, LVS_SHOWSELALWAYS, SB_SETPARTS,
                SB_SETTEXTW, STATUSCLASSNAMEW, TBSTYLE_FLAT, TBSTYLE_LIST, TCIF_TEXT, TCITEMW,
                TCM_DELETEALLITEMS, TCM_GETITEMRECT, TCM_INSERTITEMW, TCM_SETCURSEL,
                TCM_SETITEMSIZE, TCM_SETMINTABWIDTH, TCM_SETPADDING, TCS_FOCUSNEVER,
                TOOLBARCLASSNAMEW, TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW,
                TTS_ALWAYSTIP, TTTOOLINFOW, TVS_FULLROWSELECT, TVS_HASBUTTONS, TVS_LINESATROOT,
                TVS_NOHSCROLL, TVS_NONEVENHEIGHT, TVS_SHOWSELALWAYS, TVS_TRACKSELECT, WC_BUTTONW,
                WC_EDITW, WC_LISTVIEWW, WC_STATICW, WC_TABCONTROLW, WC_TREEVIEWW,
            },
            Input::KeyboardAndMouse::{EnableWindow, SetFocus},
            WindowsAndMessaging::{
                BS_PUSHBUTTON, CW_USEDEFAULT, CreateWindowExW, ES_AUTOHSCROLL, GetClientRect,
                GetSystemMetrics, GetWindowTextLengthW, GetWindowTextW, HICON, HMENU, IDC_ARROW,
                IMAGE_ICON, LR_SHARED, LoadCursorW, LoadImageW, MoveWindow, RegisterClassExW,
                SM_CXICON, SM_CXSMICON, SW_HIDE, SW_SHOW, SYSTEM_METRICS_INDEX, SendMessageW,
                SetWindowTextW, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_SETFONT, WNDCLASSEXW,
                WNDPROC, WS_CHILD, WS_CLIPCHILDREN, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_POPUP,
                WS_TABSTOP, WS_VISIBLE,
            },
        },
    },
    core::{Error, HSTRING, PCWSTR, PWSTR, Result, w},
};

use super::{
    CLASS_NAME, TITLE, crumbs,
    frame::{self, Frame},
    preview, style, theme,
};
use crate::{model::place, win::from_wide};

pub const ID_TABS: usize = 1;
pub const ID_CRUMBS: usize = 4;
pub const ID_ADDRESS: usize = 5;
pub const ID_FILTER: usize = 6;
pub const ID_BANNER: usize = 8;
pub const ID_PLACES: usize = 9;
pub const ID_LIST: usize = 10;
pub const ID_STATUS: usize = 11;
pub const ID_PREVIEW: usize = 12;

#[derive(Clone, Copy, Default)]
pub struct Ui {
    pub window: HWND,
    pub tabs: HWND,
    pub back: HWND,
    pub forward: HWND,
    pub up: HWND,
    /// Dãy thư mục bấm được; nằm chồng lên ô gõ `address`, mỗi lúc chỉ hiện một cái.
    pub crumbs: HWND,
    pub address: HWND,
    pub filter: HWND,
    /// Nút mở các điều kiện tìm.
    pub find: HWND,
    pub menu: HWND,
    pub banner: HWND,
    pub places: HWND,
    pub list: HWND,
    pub preview: HWND,
    pub status: HWND,
    /// Độ rộng của cột trái và của khung xem trước (0 là đang tắt), theo màn hình 96 dpi.
    pub side: i32,
    pub preview_side: i32,
    has_banner: bool,
    dpi: i32,
}

pub fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: con trỏ trong `lparam`, nếu có, do nơi gọi giữ sống tới hết lời gọi.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
}

pub fn text_of(window: HWND) -> String {
    // SAFETY: vùng nhớ đủ chỗ cho độ dài Windows trả lời, cộng số 0 ở cuối.
    unsafe {
        let mut buffer = vec![0; GetWindowTextLengthW(window) as usize + 1];
        GetWindowTextW(window, &mut buffer);
        from_wide(&buffer).to_string_lossy().into_owned()
    }
}

pub fn set_text(window: HWND, text: &str) {
    if text_of(window) != text {
        // SAFETY: chuỗi sống tới hết câu lệnh.
        let _ = unsafe { SetWindowTextW(window, &HSTRING::from(text)) };
    }
}

pub fn create_window(
    instance: HINSTANCE,
    procedure: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
) -> Result<HWND> {
    // SAFETY: con trỏ là chuỗi tĩnh hoặc biến cục bộ; `procedure` có đúng chữ ký.
    unsafe {
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_TREEVIEW_CLASSES | ICC_TAB_CLASSES | ICC_BAR_CLASSES,
        });
        let procedure: WNDPROC = Some(procedure);
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: procedure,
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: app_icon(instance, SM_CXICON),
            hIconSm: app_icon(instance, SM_CXSMICON),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS_NAME,
            TITLE,
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1000,
            640,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

/// Icon trong file exe (`build.rs` đặt mã 1), đúng cỡ theo màn hình.
fn app_icon(instance: HINSTANCE, metric: SYSTEM_METRICS_INDEX) -> HICON {
    // Quy ước MAKEINTRESOURCE: mã tài nguyên được truyền dưới dạng con trỏ.
    let id = PCWSTR(std::ptr::without_provenance(1));
    // SAFETY: `id` là mã số, Windows không đọc nó như con trỏ.
    unsafe {
        let size = GetSystemMetrics(metric);
        LoadImageW(Some(instance), id, IMAGE_ICON, size, size, LR_SHARED)
            .map_or(HICON::default(), |handle| HICON(handle.0))
    }
}

pub fn create(window: HWND, instance: HINSTANCE) -> Result<Ui> {
    preview::register(instance);
    let make = |class: PCWSTR, text: PCWSTR, style: u32, edge: WINDOW_EX_STYLE, id: usize| {
        // SAFETY: tên lớp và chữ là chuỗi tĩnh; `window` là cửa sổ cha còn sống.
        unsafe {
            CreateWindowExW(
                edge,
                class,
                text,
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                0,
                0,
                0,
                0,
                Some(window),
                Some(HMENU(id as *mut _)),
                Some(instance),
                None,
            )
        }
    };
    let none = WINDOW_EX_STYLE::default();
    let button = BS_PUSHBUTTON as u32;
    let input = (WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32)).0;
    let ui = Ui {
        window,
        tabs: make(WC_TABCONTROLW, w!(""), TCS_FOCUSNEVER, none, ID_TABS)?,
        back: make(
            WC_BUTTONW,
            w!("Lùi"),
            button,
            none,
            super::menus::Command::Back.id(),
        )?,
        forward: make(
            WC_BUTTONW,
            w!("Tiến"),
            button,
            none,
            super::menus::Command::Forward.id(),
        )?,
        up: make(
            WC_BUTTONW,
            w!("Lên"),
            button,
            none,
            super::menus::Command::Up.id(),
        )?,
        crumbs: make(
            TOOLBARCLASSNAMEW,
            w!(""),
            TBSTYLE_FLAT | TBSTYLE_LIST | (CCS_NOPARENTALIGN | CCS_NORESIZE | CCS_NODIVIDER) as u32,
            none,
            ID_CRUMBS,
        )?,
        address: make(WC_EDITW, w!(""), input, none, ID_ADDRESS)?,
        filter: make(WC_EDITW, w!(""), input, none, ID_FILTER)?,
        find: make(
            WC_BUTTONW,
            w!("Lọc"),
            button,
            none,
            super::menus::Command::FindMenu.id(),
        )?,
        menu: make(
            WC_BUTTONW,
            w!("Menu"),
            button,
            none,
            super::menus::Command::Menu.id(),
        )?,
        banner: make(
            WC_STATICW,
            w!(""),
            SS_NOTIFY.0 | SS_CENTERIMAGE.0 | SS_ENDELLIPSIS.0,
            none,
            ID_BANNER,
        )?,
        places: make(
            WC_TREEVIEWW,
            w!(""),
            WS_TABSTOP.0
                | TVS_FULLROWSELECT
                | TVS_HASBUTTONS
                | TVS_LINESATROOT
                | TVS_SHOWSELALWAYS
                | TVS_TRACKSELECT
                | TVS_NOHSCROLL
                | TVS_NONEVENHEIGHT,
            none,
            ID_PLACES,
        )?,
        list: make(
            WC_LISTVIEWW,
            w!(""),
            WS_TABSTOP.0
                | LVS_REPORT
                | LVS_OWNERDATA
                | LVS_SHOWSELALWAYS
                | LVS_EDITLABELS
                | LVS_AUTOARRANGE
                | LVS_SHAREIMAGELISTS,
            none,
            ID_LIST,
        )?,
        preview: make(preview::CLASS, w!(""), WS_CLIPCHILDREN.0, none, ID_PREVIEW)?,
        status: make(
            STATUSCLASSNAMEW,
            w!(""),
            (CCS_NOPARENTALIGN | CCS_NORESIZE) as u32,
            none,
            ID_STATUS,
        )?,
        side: 210,
        dpi: 96,
        ..Default::default()
    };
    crumbs::prepare(ui.crumbs);
    add_hints(ui, instance);
    preview::prepare(ui.preview, instance);
    // SAFETY: các cửa sổ vừa tạo; chuỗi tĩnh.
    unsafe {
        let _ = ShowWindow(ui.address, SW_HIDE);
    }
    let style = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
    send(
        ui.list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        style as usize,
        style as isize,
    );
    send(
        ui.list,
        LVM_SETCALLBACKMASK,
        super::list::CALLBACK_STATES as usize,
        0,
    );
    theme::start(ui);
    Ok(ui)
}

/// Chú thích khi chỉ chuột vào ba nút chỉ có ký hiệu.
fn add_hints(ui: Ui, instance: HINSTANCE) {
    // SAFETY: các cửa sổ vừa tạo; chuỗi tĩnh; `info` sống tới hết lời gọi.
    unsafe {
        let hints = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            w!(""),
            WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP),
            0,
            0,
            0,
            0,
            Some(ui.window),
            None,
            Some(instance),
            None,
        );
        let Ok(hints) = hints else { return };
        for (button, text) in [
            (ui.back, w!("Lùi (Alt+←)")),
            (ui.forward, w!("Tiến (Alt+→)")),
            (ui.up, w!("Lên một cấp (Alt+↑)")),
        ] {
            let info = TTTOOLINFOW {
                cbSize: size_of::<TTTOOLINFOW>() as u32,
                uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                hwnd: ui.window,
                uId: button.0 as usize,
                lpszText: PWSTR(text.as_ptr().cast_mut()),
                ..Default::default()
            };
            send(hints, TTM_ADDTOOLW, 0, &raw const info as isize);
        }
    }
}

/// Chỗ đặt cửa sổ; nếu màn hình cũ không còn thì đặt giữa màn hình chính.
pub fn on_screen(x: i32, y: i32, width: i32, height: i32) -> (i32, i32, i32, i32) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` là biến cục bộ, cỡ đã điền.
    unsafe {
        let title = POINT {
            x: x.saturating_add(60),
            y: y.saturating_add(10),
        };
        if x != i32::MIN && !MonitorFromPoint(title, MONITOR_DEFAULTTONULL).is_invalid() {
            return (x, y, width, height);
        }
        let main = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let _ = GetMonitorInfoW(main, &mut info);
    }
    let area = info.rcWork;
    let (wide, high) = (area.right - area.left, area.bottom - area.top);
    if wide <= 0 || high <= 0 {
        return (0, 0, width, height);
    }
    let (width, height) = (width.min(wide), height.min(high));
    (
        area.left + (wide - width) / 2,
        area.top + (high - height) / 2,
        width,
        height,
    )
}

impl Ui {
    pub fn font(&self) -> HFONT {
        theme::fonts().normal
    }
    pub fn scale(&self, value: i32) -> i32 {
        style::scale(value, self.dpi)
    }
    pub fn unscale(&self, value: i32) -> i32 {
        (value * 96 + self.dpi / 2) / self.dpi
    }

    pub fn set_dpi(&mut self, dpi: i32) {
        self.dpi = dpi.max(48);
        // Bộ cũ chỉ mất ở cuối hàm, khi mọi control đã nhận phông mới.
        let _old = theme::replace_fonts(self.dpi);
        let font = self.font().0 as usize;
        for control in [
            self.tabs,
            self.back,
            self.forward,
            self.up,
            self.crumbs,
            self.address,
            self.filter,
            self.find,
            self.menu,
            self.banner,
            self.places,
            self.list,
            self.preview,
            self.status,
        ] {
            send(control, WM_SETFONT, font, 1);
        }
        super::places::measure(*self);
        // Cấp cuối của dãy thư mục vẽ chữ đậm, nên đo mọi cấp bằng chữ đậm cho đủ chỗ.
        send(self.crumbs, WM_SETFONT, theme::fonts().strong.0 as usize, 1);
        // Đệm hai đầu 16, cộng 3 điểm hở giữa hai tab.
        // Mặc định Windows bắt mọi tab rộng bằng nhau một mức, làm tab "+" quá rộng.
        send(self.tabs, TCM_SETMINTABWIDTH, 0, self.scale(29) as isize);
        send(self.tabs, TCM_SETPADDING, 0, self.scale(17) as isize);
        send(
            self.tabs,
            TCM_SETITEMSIZE,
            0,
            (self.scale(29) << 16) as isize,
        );
    }

    pub fn layout(&self) {
        let mut area = RECT::default();
        // SAFETY: các cửa sổ con còn sống; `area` là biến cục bộ.
        unsafe {
            let _ = GetClientRect(self.window, &mut area);
            let (width, height) = (area.right, area.bottom);
            let px = |value| self.scale(value);
            let place = |control: HWND, x: i32, y: i32, w: i32, h: i32| {
                let _ = MoveWindow(control, x, y, w.max(0), h.max(0), true);
            };
            // Windows chừa 2 điểm trước tab đầu tiên và ở trên mọi tab.
            let mut tab = RECT::default();
            send(self.tabs, TCM_GETITEMRECT, 0, &raw mut tab as isize);
            let left = px(8) - 2;
            let (strip, tall) = (px(36), tab.bottom);
            place(self.tabs, left, strip - tall, width - left, tall);
            let (row, high) = (px(41), px(28));
            place(self.back, px(8), row, high, high);
            place(self.forward, px(39), row, high, high);
            place(self.up, px(70), row, high, high);
            place(self.find, width - px(151), row, px(64), high);
            place(self.menu, width - px(84), row, px(76), high);
            let search = RECT {
                left: width - px(337),
                top: row,
                right: width - px(157),
                bottom: row + high,
            };
            let address = RECT {
                left: px(104),
                right: search.left - px(6),
                ..search
            };
            let wide = address.right - address.left;
            place(self.crumbs, address.left, row, wide, high);
            crumbs::fit(self.crumbs);
            // Ô gõ cao đúng một dòng chữ, nằm giữa ô bo góc do cửa sổ chính vẽ.
            let line = theme::fonts().line;
            let middle = row + (high - line) / 2;
            let inner = px(30);
            place(self.filter, search.left + inner, middle, px(180 - 38), line);
            place(
                self.address,
                address.left + px(9),
                middle,
                wide - px(18),
                line,
            );
            let mut y = px(74);
            let bar = RECT {
                left: 0,
                top: strip,
                right: width,
                bottom: y,
            };
            let _ = ShowWindow(self.banner, if self.has_banner { SW_SHOW } else { SW_HIDE });
            if self.has_banner {
                place(self.banner, 0, y, width, high);
                y += high;
            }
            let bottom = height - px(34);
            place(self.status, 0, bottom, width, height - bottom);
            y += px(8);
            let [side, end] = self.edges(width);
            let left = px(8);
            place(self.places, left, y, side - px(4) - left, bottom - y);
            let card = |left: i32, right: i32| RECT {
                left,
                top: y,
                right,
                bottom,
            };
            let mut cards = [card(side + px(4), end), RECT::default()];
            let has_preview = self.preview_side > 0;
            if has_preview {
                cards[1] = card(end + px(8), width - px(8));
            }
            let _ = ShowWindow(self.preview, if has_preview { SW_SHOW } else { SW_HIDE });
            for (control, card) in [(self.list, cards[0]), (self.preview, cards[1])] {
                // Viền 1 điểm và 4 điểm hở, để góc bo không bị che.
                let edge = px(1) + px(4);
                let (wide, high) = (card.right - card.left, card.bottom - card.top);
                let (wide, high) = (wide - 2 * edge, high - 2 * edge);
                place(control, card.left + edge, card.top + edge, wide, high);
            }
            frame::set(
                self.window,
                Frame {
                    bar,
                    search,
                    address,
                    cards,
                    filter: self.filter,
                    typed: self.address,
                },
            );
            let parts = [width / 3, -1];
            send(
                self.status,
                SB_SETPARTS,
                parts.len(),
                parts.as_ptr() as isize,
            );
        }
    }

    /// Giữa khe của cột trái, và mép phải khung danh sách. Danh sách luôn còn chỗ để đọc được tên file.
    pub fn edges(&self, width: i32) -> [i32; 2] {
        let least = self.scale(220);
        let side = self.scale(self.side).min((width - least).max(0));
        let last = width - self.scale(8);
        if self.preview_side == 0 {
            return [side, last];
        }
        let end = last - self.scale(self.preview_side);
        [side, end.max(side + least).min(last)]
    }

    pub fn set_status(&self, left: &str, right: &str) {
        for (index, text) in [left, right].into_iter().enumerate() {
            let text = HSTRING::from(text);
            send(self.status, SB_SETTEXTW, index, text.as_ptr() as isize);
        }
    }

    pub fn set_tabs(&self, names: &[String], active: usize) {
        send(self.tabs, TCM_DELETEALLITEMS, 0, 0);
        for (index, name) in names.iter().map(String::as_str).chain(["+"]).enumerate() {
            let text = HSTRING::from(name);
            let item = TCITEMW {
                mask: TCIF_TEXT,
                pszText: PWSTR(text.as_ptr().cast_mut()),
                ..Default::default()
            };
            send(self.tabs, TCM_INSERTITEMW, index, &raw const item as isize);
        }
        send(self.tabs, TCM_SETCURSEL, active, 0);
    }

    pub fn set_address(&self, folder: &Path) {
        let title = place::title(folder);
        if place::is_virtual(folder) {
            set_text(self.address, &title);
        } else {
            set_text(self.address, &folder.to_string_lossy());
        }
        crumbs::show(self.crumbs, folder);
        set_text(self.window, &format!("{title} - QCfile"));
    }
    /// Nút điều kiện có dấu chấm khi đang có điều kiện.
    pub fn show_finding(&self, active: bool) {
        set_text(self.find, if active { "Lọc ●" } else { "Lọc" });
    }
    /// Đổi giữa ô gõ đường dẫn và dãy thư mục.
    pub fn show_address_box(&self, typing: bool) {
        let (shown, hidden) = if typing {
            (self.address, self.crumbs)
        } else {
            (self.crumbs, self.address)
        };
        // SAFETY: hai control còn sống.
        unsafe {
            let _ = ShowWindow(hidden, SW_HIDE);
            let _ = ShowWindow(shown, SW_SHOW);
        }
        frame::boxes_changed(self.window);
    }
    pub fn set_filter(&self, text: &str) {
        set_text(self.filter, text);
    }

    pub fn set_navigation(&self, back: bool, forward: bool, up: bool) {
        for (button, enabled) in [(self.back, back), (self.forward, forward), (self.up, up)] {
            // SAFETY: nút còn sống.
            let _ = unsafe { EnableWindow(button, enabled) };
        }
    }

    pub fn set_banner(&mut self, text: Option<&str>) {
        self.has_banner = text.is_some();
        if let Some(text) = text {
            set_text(self.banner, &format!("   {text}"));
        }
        self.layout();
    }

    /// Màu của dải chế độ thử. `None` là control khác.
    pub fn banner_color(&self, control: HWND, dc: WPARAM) -> Option<isize> {
        let colors = theme::colors();
        (control == self.banner).then(|| theme::color(dc, colors.warn, colors.banner))
    }

    pub fn focus_list(&self) {
        self.focus(self.list);
    }
    pub fn focus(&self, control: HWND) {
        // SAFETY: control còn sống, cùng luồng.
        let _ = unsafe { SetFocus(Some(control)) };
    }
    pub fn repaint_list(&self) {
        // SAFETY: control còn sống.
        let _ = unsafe { InvalidateRect(Some(self.list), None, false) };
    }
}
