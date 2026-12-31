//! Cột trái: thư mục đã ghim, thư mục hay dùng, ổ đĩa, Thùng rác. Các thư mục con bung ra được thì do
//! `branches.rs` lo.

use std::{cell::RefCell, path::PathBuf};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{HDC, ScreenToClient},
        UI::{
            Controls::{
                CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDIS_FOCUS, CDIS_HOT, CDRF_DODEFAULT,
                CDRF_NOTIFYITEMDRAW, CDRF_SKIPDEFAULT, HIMAGELIST, HTREEITEM, NMCUSTOMDRAW,
                NMTVCUSTOMDRAW, TREE_VIEW_ITEM_STATE_FLAGS, TVE_EXPAND, TVE_TOGGLE, TVGN_CARET,
                TVGN_CHILD, TVGN_DROPHILITE, TVGN_NEXT, TVGN_NEXTVISIBLE, TVGN_PARENT, TVGN_ROOT,
                TVHITTESTINFO, TVHT_ONITEM, TVHT_ONITEMRIGHT, TVI_LAST, TVI_ROOT, TVIF_CHILDREN,
                TVIF_IMAGE, TVIF_PARAM, TVIF_SELECTEDIMAGE, TVIF_STATE, TVIF_TEXT, TVINSERTSTRUCTW,
                TVINSERTSTRUCTW_0, TVIS_DROPHILITED, TVIS_EXPANDED, TVIS_SELECTED,
                TVITEMEXW_CHILDREN, TVITEMW, TVM_DELETEITEM, TVM_EXPAND, TVM_GETIMAGELIST,
                TVM_GETINDENT, TVM_GETITEMW, TVM_GETNEXTITEM, TVM_HITTEST, TVM_INSERTITEMW,
                TVM_SELECTITEM, TVM_SETIMAGELIST, TVM_SETINDENT, TVM_SETITEMHEIGHT, TVM_SETITEMW,
                TVSIL_NORMAL,
            },
            HiDpi::GetSystemMetricsForDpi,
            Input::KeyboardAndMouse::GetFocus,
            Shell::{
                FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music,
                FOLDERID_Pictures, FOLDERID_Videos,
            },
            WindowsAndMessaging::{
                GWL_STYLE, GetCursorPos, GetWindowLongPtrW, GetWindowRect, SM_CXVSCROLL,
                WM_SETREDRAW, WS_VSCROLL,
            },
        },
    },
    core::{HSTRING, PWSTR},
};

use super::{
    App,
    controls::{Ui, send},
    icons,
    parts::{self, State},
    rows,
    style::glyph,
    theme,
};
use crate::{
    model::{format, place},
    win::known_folder,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Tiêu đề của nhóm.
    Title,
    /// Một mục trong nhóm.
    Item,
    /// Đứng riêng, không thuộc nhóm nào.
    Alone,
    /// Thư mục con bung ra từ một mục khác.
    Branch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub label: String,
    /// Tiêu đề của nhóm thường không có đường dẫn.
    pub path: Option<PathBuf>,
    pub pinned: bool,
    pub level: Level,
    pub icon: i32,
    /// Ký hiệu vẽ thay icon; thư mục con bung ra thì không có.
    pub glyph: Option<u16>,
    /// Có thể bung ra thư mục con.
    pub has_more: bool,
}

impl Place {
    pub fn folder(label: String, path: PathBuf, icon: i32, level: Level) -> Self {
        Self {
            label,
            path: Some(path),
            pinned: false,
            level,
            icon,
            glyph: None,
            has_more: true,
        }
    }
}

impl App {
    fn all_places(&self) -> Vec<Place> {
        let folder = icons::by_kind("", true);
        let title = |label: &str, path: Option<PathBuf>| Place {
            label: label.into(),
            path,
            pinned: false,
            level: Level::Title,
            icon: folder,
            glyph: None,
            has_more: false,
        };
        let mut places = Vec::new();
        if !self.settings.pins.is_empty() {
            places.push(title("Ghim", None));
            places.extend(self.settings.pins.iter().map(|path| Place {
                pinned: true,
                glyph: Some(glyph::FOLDER),
                ..Place::folder(place::title(path), path.clone(), folder, Level::Item)
            }));
        }
        places.push(title("Thư mục", None));
        let common = [
            ("Màn hình nền", glyph::DESKTOP, &FOLDERID_Desktop),
            ("Tải về", glyph::DOWNLOAD, &FOLDERID_Downloads),
            ("Tài liệu", glyph::DOCUMENT, &FOLDERID_Documents),
            ("Ảnh", glyph::PICTURE, &FOLDERID_Pictures),
            ("Nhạc", glyph::MUSIC, &FOLDERID_Music),
            ("Video", glyph::VIDEO, &FOLDERID_Videos),
        ];
        places.extend(common.into_iter().filter_map(|(label, code, id)| {
            let path = known_folder(id)?;
            Some(Place {
                glyph: Some(code),
                ..Place::folder(label.into(), path, folder, Level::Item)
            })
        }));
        let computer = PathBuf::from(place::COMPUTER);
        places.push(Place {
            icon: icons::computer(),
            ..title(&place::title(&computer), Some(computer))
        });
        for drive in &self.drives {
            let letter = drive.root.to_string_lossy();
            let mut label = letter.trim_end_matches('\\').to_owned();
            if !drive.label.is_empty() {
                label += &format!(" {}", drive.label);
            }
            if let Some(free) = drive.free {
                label += &format!(" (trống {})", format::size(free));
            }
            let icon = icons::drive(&letter);
            places.push(Place {
                glyph: Some(glyph::DRIVE),
                ..Place::folder(label, drive.root.clone(), icon, Level::Item)
            });
        }
        let bin = PathBuf::from(place::BIN);
        places.push(Place {
            has_more: false,
            glyph: Some(glyph::BIN),
            ..Place::folder(place::title(&bin), bin, icons::bin(), Level::Alone)
        });
        places
    }

    /// Cập nhật cột trái, chỉ khi có gì đổi.
    pub fn show_places(&mut self) {
        let places = self.all_places();
        let old = &self.places[..self.fixed_places];
        if places != *old {
            let same_shape = places.len() == old.len()
                && places.iter().zip(old).all(|(new, old)| {
                    (&new.path, new.pinned, new.level) == (&old.path, old.pinned, old.level)
                });
            if same_shape {
                // Chỉ đổi chữ, như chỗ trống của ổ đĩa: giữ các thư mục đang bung.
                self.rename_places(&places);
            } else {
                self.fill_places(places);
            }
        }
        self.mark_place();
    }

    fn rename_places(&mut self, places: &[Place]) {
        for (item, index) in items(self.ui) {
            let Some(place) = places
                .get(index)
                .filter(|place| **place != self.places[index])
            else {
                continue;
            };
            let text = HSTRING::from(&place.label);
            let info = TVITEMW {
                mask: TVIF_TEXT | TVIF_IMAGE | TVIF_SELECTEDIMAGE,
                hItem: item,
                pszText: PWSTR(text.as_ptr().cast_mut()),
                iImage: place.icon,
                iSelectedImage: place.icon,
                ..Default::default()
            };
            send(self.ui.places, TVM_SETITEMW, 0, &raw const info as isize);
        }
        self.places[..places.len()].clone_from_slice(places);
    }

    fn fill_places(&mut self, places: Vec<Place>) {
        let ui = self.ui;
        self.branches.restart();
        self.fixed_places = places.len();
        self.places = places;
        send(ui.places, WM_SETREDRAW, 0, 0);
        let images = icons::system_list().0;
        send(ui.places, TVM_SETIMAGELIST, TVSIL_NORMAL as usize, images);
        measure(ui);
        send(ui.places, TVM_DELETEITEM, 0, TVI_ROOT.0);
        let mut group = TVI_ROOT;
        let mut groups = Vec::new();
        for (index, place) in self.places.iter().enumerate() {
            let parent = if place.level == Level::Item {
                group
            } else {
                TVI_ROOT
            };
            let made = insert(ui, parent, index, place);
            if place.level == Level::Title {
                group = made;
                groups.push(made);
            }
        }
        for group in groups {
            send(ui.places, TVM_EXPAND, TVE_EXPAND.0 as usize, group.0);
        }
        send(ui.places, WM_SETREDRAW, 1, 0);
        self.reopen_branches();
    }

    /// Dựng lại cột trái từ đầu, khi đổi cách hiện file ẩn.
    pub fn rebuild_places(&mut self) {
        let places = self.all_places();
        self.fill_places(places);
        self.mark_place();
    }

    /// Đánh dấu chỗ đang xem, nếu nó đang hiện trong cột trái.
    pub fn mark_place(&self) {
        let current = self.folder();
        let item = items(self.ui).into_iter().find(|(_, index)| {
            self.places
                .get(*index)
                .is_some_and(|place| place.path.as_ref() == Some(&current))
        });
        send(
            self.ui.places,
            TVM_SELECTITEM,
            TVGN_CARET as usize,
            item.map_or(0, |(item, _)| item.0),
        );
    }
}

/// Phần của `Place` cần lúc vẽ.
#[derive(Clone, Copy)]
struct Sign {
    level: Level,
    glyph: Option<u16>,
}

thread_local! {
    /// Theo số thứ tự trong `places`. Để riêng vì Windows có thể xin vẽ ngay lúc `APP` đang được mượn.
    static SIGNS: RefCell<Vec<Sign>> = const { RefCell::new(Vec::new()) };
}

/// Mã có hình trong phông của máy này.
fn drawable(code: u16) -> u16 {
    if theme::fonts().has(code) {
        code
    } else if code == glyph::MUSIC {
        glyph::MUSIC_OLD
    } else {
        glyph::FOLDER
    }
}

/// Đặt chiều cao dòng và độ thụt của mỗi cấp.
pub fn measure(ui: Ui) {
    send(ui.places, TVM_SETITEMHEIGHT, ui.scale(26) as usize, 0);
    send(ui.places, TVM_SETINDENT, ui.scale(10) as usize, 0);
}

/// Trả lời cho Windows ở từng bước vẽ cột trái.
pub fn draw(tree: HWND, lparam: LPARAM) -> isize {
    // SAFETY: NM_CUSTOMDRAW của cây luôn đi với NMTVCUSTOMDRAW.
    let info = unsafe { &(*(lparam.0 as *const NMTVCUSTOMDRAW)).nmcd };
    let answer = match info.dwDrawStage {
        CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW,
        CDDS_ITEMPREPAINT => {
            draw_branch(tree, info);
            CDRF_SKIPDEFAULT
        }
        _ => CDRF_DODEFAULT,
    };
    answer as isize
}

fn draw_branch(tree: HWND, info: &NMCUSTOMDRAW) {
    let item = HTREEITEM(info.dwItemSpec as isize);
    let mut text = [0u16; 300];
    let mut found = TVITEMW {
        mask: TVIF_TEXT | TVIF_PARAM | TVIF_IMAGE | TVIF_CHILDREN | TVIF_STATE,
        hItem: item,
        pszText: PWSTR(text.as_mut_ptr()),
        cchTextMax: text.len() as i32,
        stateMask: TREE_VIEW_ITEM_STATE_FLAGS(!0),
        ..Default::default()
    };
    send(tree, TVM_GETITEMW, 0, &raw mut found as isize);
    let index = found.lParam.0 as usize;
    let Some(sign) = SIGNS.with_borrow(|signs| signs.get(index).copied()) else {
        return;
    };
    let level = match sign.level {
        Level::Title => 0,
        Level::Item | Level::Alone => 1,
        Level::Branch => {
            let up = |item: isize| send(tree, TVM_GETNEXTITEM, TVGN_PARENT as usize, item);
            std::iter::successors(Some(up(item.0)), |item| Some(up(*item)))
                .take_while(|item| *item != 0)
                .count() as i32
        }
    };
    let has = |state: TREE_VIEW_ITEM_STATE_FLAGS| found.state.0 & state.0 != 0;
    // SAFETY: chỉ đọc trạng thái.
    let has_focus = unsafe { GetFocus() } == tree;
    let state = State {
        is_selected: has(TVIS_SELECTED) || has(TVIS_DROPHILITED),
        is_hot: info.uItemState.0 & CDIS_HOT.0 != 0,
        is_active: true,
        has_ring: has_focus && info.uItemState.0 & CDIS_FOCUS.0 != 0,
    };
    let text = crate::win::from_wide(&text);
    let branch = parts::Branch {
        text: &text.to_string_lossy(),
        glyph: sign.glyph,
        level,
        has_children: found.cChildren.0 != 0,
        is_open: has(TVIS_EXPANDED),
        indent: send(tree, TVM_GETINDENT, 0, 0) as i32,
    };
    let icon = |dc: HDC, area: RECT| {
        let images = send(tree, TVM_GETIMAGELIST, TVSIL_NORMAL as usize, 0);
        rows::draw_icon(dc, area, HIMAGELIST(images), found.iImage, 0);
    };
    let look = (&theme::colors(), &*theme::fonts());
    // SAFETY: `info` là của dòng đang vẽ.
    unsafe { parts::branch(info, &branch, icon, state, look) };
}

/// Bấm vào mũi tên ở mép phải của tiêu đề nhóm. `true` là đã bung hay thu nhóm đó.
pub fn toggle_title(ui: Ui) -> bool {
    let (mut point, mut all) = (POINT::default(), RECT::default());
    // SAFETY: các biến cục bộ; control còn sống.
    unsafe {
        let _ = GetCursorPos(&mut point);
        let _ = GetWindowRect(ui.places, &mut all);
        let bar = GetSystemMetricsForDpi(SM_CXVSCROLL, theme::fonts().dpi as u32);
        let style = GetWindowLongPtrW(ui.places, GWL_STYLE) as u32;
        if style & WS_VSCROLL.0 != 0 {
            all.right -= bar;
        }
    }
    let Some((item, index)) = row_at(ui, point) else {
        return false;
    };
    let is_title = SIGNS.with_borrow(|signs| {
        signs
            .get(index)
            .is_some_and(|sign| sign.level == Level::Title)
    });
    let is_arrow = point.x >= all.right - ui.scale(parts::TITLE_ARROW);
    if is_title && is_arrow {
        send(ui.places, TVM_EXPAND, TVE_TOGGLE.0 as usize, item.0);
    }
    is_title && is_arrow
}

fn next(ui: Ui, how: u32, from: HTREEITEM) -> HTREEITEM {
    HTREEITEM(send(ui.places, TVM_GETNEXTITEM, how as usize, from.0))
}

/// Mọi dòng không bị thu vào trong dòng khác, và số thứ tự của nó trong `places`.
pub fn items(ui: Ui) -> Vec<(HTREEITEM, usize)> {
    let mut found = Vec::new();
    let mut item = next(ui, TVGN_ROOT, HTREEITEM::default());
    while item.0 != 0 {
        found.push((item, index_of(ui, item)));
        item = next(ui, TVGN_NEXTVISIBLE, item);
    }
    found
}

/// Các dòng ngay bên trong một dòng.
pub fn children(ui: Ui, parent: HTREEITEM) -> Vec<HTREEITEM> {
    let mut found = Vec::new();
    let mut item = next(ui, TVGN_CHILD, parent);
    while item.0 != 0 {
        found.push(item);
        item = next(ui, TVGN_NEXT, item);
    }
    found
}

pub fn index_of(ui: Ui, item: HTREEITEM) -> usize {
    let mut info = TVITEMW {
        mask: TVIF_PARAM,
        hItem: item,
        ..Default::default()
    };
    send(ui.places, TVM_GETITEMW, 0, &raw mut info as isize);
    info.lParam.0 as usize
}

pub fn insert(ui: Ui, parent: HTREEITEM, index: usize, place: &Place) -> HTREEITEM {
    let text = HSTRING::from(&place.label);
    let sign = Sign {
        level: place.level,
        glyph: place.glyph.map(drawable),
    };
    SIGNS.with_borrow_mut(|signs| {
        signs.truncate(index);
        signs.push(sign);
    });
    let mut item = TVITEMW {
        mask: TVIF_TEXT | TVIF_PARAM | TVIF_IMAGE | TVIF_SELECTEDIMAGE,
        pszText: PWSTR(text.as_ptr().cast_mut()),
        lParam: LPARAM(index as isize),
        iImage: place.icon,
        iSelectedImage: place.icon,
        ..Default::default()
    };
    if place.has_more {
        // Hiện dấu bung ra trước khi biết bên trong có gì.
        item.mask |= TVIF_CHILDREN;
        item.cChildren = TVITEMEXW_CHILDREN(1);
    }
    let insert = TVINSERTSTRUCTW {
        hParent: parent,
        hInsertAfter: TVI_LAST,
        Anonymous: TVINSERTSTRUCTW_0 { item },
    };
    HTREEITEM(send(
        ui.places,
        TVM_INSERTITEMW,
        0,
        &raw const insert as isize,
    ))
}

/// Dòng đang được chọn bằng bàn phím.
pub fn chosen(ui: Ui) -> usize {
    let item = next(ui, TVGN_CARET, HTREEITEM::default());
    if item.0 == 0 {
        usize::MAX
    } else {
        index_of(ui, item)
    }
}

/// Dòng dưới con trỏ chuột.
pub fn under_mouse(ui: Ui) -> usize {
    let mut point = POINT::default();
    // SAFETY: `point` là biến cục bộ.
    let _ = unsafe { GetCursorPos(&mut point) };
    row_at(ui, point).map_or(usize::MAX, |(_, index)| index)
}

/// Làm sáng dòng sẽ nhận file đang kéo.
pub fn mark_drop(ui: Ui, item: Option<HTREEITEM>) {
    send(
        ui.places,
        TVM_SELECTITEM,
        TVGN_DROPHILITE as usize,
        item.unwrap_or_default().0,
    );
}

/// Dòng ở một điểm trên màn hình, và số thứ tự của nó trong `places`.
pub fn row_at(ui: Ui, at: POINT) -> Option<(HTREEITEM, usize)> {
    let mut point = at;
    // SAFETY: `point` là biến cục bộ.
    let _ = unsafe { ScreenToClient(ui.places, &mut point) };
    let mut info = TVHITTESTINFO {
        pt: point,
        ..Default::default()
    };
    send(ui.places, TVM_HITTEST, 0, &raw mut info as isize);
    let on_item = info.flags.0 & (TVHT_ONITEM.0 | TVHT_ONITEMRIGHT.0) != 0;
    (on_item && info.hItem.0 != 0).then(|| (info.hItem, index_of(ui, info.hItem)))
}
