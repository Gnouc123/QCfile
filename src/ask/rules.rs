//! Khi nào hỏi QCsearch được, và câu trả lời của nó có đủ không.

use super::message::MOST;
use crate::model::{
    text::fold,
    view::{Find, View},
};

/// `is_again`: tìm lại sau khi sửa file hay bấm F5. Lúc đó QCsearch có thể chưa biết file vừa đổi.
pub fn can_ask(view: &View, is_again: bool) -> bool {
    let words = fold(&view.filter);
    // Ngoài ASCII thì hai app bỏ dấu khác nhau, ví dụ chữ Nhật, chữ Hàn.
    !is_again && view.find == Find::default() && words.is_ascii() && !words.contains('"')
}

const SLASH: u16 = b'\\' as u16;

/// Chữ thường của một đơn vị UTF-16, như Windows so tên file: từng đơn vị một, không bỏ dấu.
fn lower(unit: u16) -> u16 {
    let Some(letter) = char::from_u32(u32::from(unit)) else {
        return unit;
    };
    let mut lower = letter.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(only), None) => u16::try_from(u32::from(only)).unwrap_or(unit),
        _ => unit,
    }
}

/// Hai tên là một, chỉ khác chữ hoa chữ thường.
pub fn is_same(a: &[u16], b: &[u16]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| lower(*a) == lower(*b))
}

/// Tên của một mục, không phải đường đi hay mẫu tìm.
pub fn is_name(name: &[u16]) -> bool {
    let odd = |unit: &u16| *unit < 32 || r#"\/:*?"<>|"#.encode_utf16().any(|bad| bad == *unit);
    let is_dots = name.len() <= 2 && name.iter().all(|unit| *unit == u16::from(b'.'));
    !is_dots && !name.iter().any(odd)
}

/// Vị trí bắt đầu phần nằm trong `folder`; `None` là ở ngoài.
pub fn inside(path: &[u16], folder: &[u16]) -> Option<usize> {
    let folder = folder.strip_suffix(&[SLASH]).unwrap_or(folder);
    let (start, rest) = path.split_at_checked(folder.len())?;
    (is_same(start, folder) && rest.len() > 1 && rest[0] == SLASH).then_some(folder.len() + 1)
}

/// `total` là số mục QCsearch tìm thấy, `received` là số mục nó gửi sang.
pub fn is_whole(total: u64, received: usize, excluded: &[String], folder: &str) -> bool {
    let units = |text: &str| -> Vec<u16> { text.trim_end_matches('\\').encode_utf16().collect() };
    let folder = units(folder);
    total <= u64::from(MOST)
        && received as u64 == total
        && excluded.iter().all(|other| {
            let other = units(other);
            !is_same(&other, &folder)
                && inside(&other, &folder).is_none()
                && inside(&folder, &other).is_none()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        entry::Sort,
        view::{Days, When},
    };

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn nam_trong_thu_muc() {
        let at = |path: &str, folder: &str| {
            let path = units(path);
            inside(&path, &units(folder)).map(|start| String::from_utf16(&path[start..]).unwrap())
        };
        assert_eq!(at(r"D:\Kho\a", r"D:\Kho").as_deref(), Some("a"));
        assert_eq!(at(r"d:\KHO\Con\a", r"D:\Kho").as_deref(), Some(r"Con\a"));
        assert_eq!(at(r"D:\KHỔ\a", r"D:\Khổ").as_deref(), Some("a"));
        for outside in [
            r"D:\Khổ\a",
            r"D:\Khoa\a",
            r"D:\Kho",
            r"D:\Kho\",
            r"C:\Kho\a",
            "",
        ] {
            assert_eq!(at(outside, r"D:\Kho"), None, "{outside}");
        }
        assert_eq!(at(r"D:\Kho\a", r"D:\").as_deref(), Some(r"Kho\a"));
        assert_eq!(at(r"E:\Kho\a", r"D:\"), None);
    }

    #[test]
    fn ten_la() {
        for good in ["a", ".gitignore", "...", "Hóa đơn 1.pdf", "a."] {
            assert!(is_name(&units(good)), "{good}");
        }
        for bad in ["", ".", "..", "a*", "a?b", r"a\b", "a/b", "a:b", "a\nb"] {
            assert!(!is_name(&units(bad)), "{bad}");
        }
    }

    #[test]
    fn du_hay_thieu() {
        let whole = |total, received, excluded: &[&str]| {
            let excluded: Vec<String> = excluded.iter().map(|path| (*path).to_owned()).collect();
            is_whole(total, received, &excluded, r"D:\Kho")
        };
        assert!(whole(200, 200, &[]) && whole(0, 0, &[]));
        assert!(!whole(201, 200, &[]) && !whole(200, 199, &[]));
        for near in [r"D:\Kho\Tam", r"d:\", r"D:\Kho", r"d:\kho\"] {
            assert!(!whole(1, 1, &[r"C:\Windows", near]), "{near}");
        }
        assert!(whole(1, 1, &[r"D:\Khoa", r"D:\Khổ", r"C:\"]));
        assert!(!is_whole(1, 1, &[r"D:\Tam".to_owned()], r"D:\"));
    }

    #[test]
    fn khi_nao_hoi_duoc() {
        let view = |filter: &str| View {
            filter: filter.into(),
            find: Find::default(),
            show_hidden: false,
            sort: Sort::default(),
            group: None,
            days: Days::default(),
            is_flat: false,
        };
        assert!(can_ask(&view("Hóa Đơn"), false));
        assert!(!can_ask(&view("Hóa Đơn"), true));
        assert!(!can_ask(&view("請求書"), false));
        assert!(!can_ask(&view("a\"b"), false));
        let mut dated = view("hoa");
        dated.find.when = Some(When::Today);
        assert!(!can_ask(&dated, false));
    }
}
