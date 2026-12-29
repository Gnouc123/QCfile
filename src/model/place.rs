//! Hai nơi không phải thư mục trên ổ đĩa mà app vẫn mở được như thư mục: This PC và Thùng rác.
//! Mỗi nơi mang một đường dẫn riêng, bắt đầu bằng `::` nên không trùng đường dẫn thật nào.

use std::path::{Path, PathBuf};

pub const COMPUTER: &str = "::may-tinh";
pub const BIN: &str = "::thung-rac";

/// Tên và các cách gọi khác, gồm cả mã Windows dùng khi nhờ app khác mở.
const NAMES: [(&str, &str, &[&str]); 2] = [
    (
        COMPUTER,
        "This PC",
        &[
            "máy tính",
            "pc này",
            "::{20d04fe0-3aea-1069-a2d8-08002b30309d}",
            "shell:mycomputerfolder",
        ],
    ),
    (
        BIN,
        "Thùng rác",
        &[
            "recycle bin",
            "::{645ff040-5081-101b-9f08-00aa002f954e}",
            "shell:recyclebinfolder",
        ],
    ),
];

pub fn is_computer(path: &Path) -> bool {
    path == Path::new(COMPUTER)
}
pub fn is_bin(path: &Path) -> bool {
    path == Path::new(BIN)
}
pub fn is_virtual(path: &Path) -> bool {
    is_computer(path) || is_bin(path)
}

/// Người dùng gõ tên nơi này vào thanh địa chỉ, hoặc Windows nhờ app mở nó.
pub fn named(text: &str) -> Option<PathBuf> {
    let text = text.trim().to_lowercase();
    NAMES
        .iter()
        .find(|(path, title, others)| {
            text == *path || text == title.to_lowercase() || others.contains(&&*text)
        })
        .map(|(path, ..)| PathBuf::from(path))
}

/// Tên để hiện: tên thư mục, `C:\` với gốc ổ đĩa, hoặc "This PC".
pub fn title(path: &Path) -> String {
    if let Some((_, title, _)) = NAMES.iter().find(|(known, ..)| path == Path::new(known)) {
        return (*title).to_owned();
    }
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Nơi ở trên một cấp. Trên gốc ổ đĩa là This PC.
pub fn parent(path: &Path) -> Option<PathBuf> {
    if is_virtual(path) {
        return None;
    }
    match path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        Some(parent) => Some(parent.to_owned()),
        None => is_drive(path).then(|| COMPUTER.into()),
    }
}

/// Cùng một nơi, không kể chữ hoa thường và dấu `\` cuối.
pub fn is_same(one: &Path, other: &Path) -> bool {
    let plain = |path: &Path| {
        let text = path.to_string_lossy().to_lowercase();
        text.trim_end_matches('\\').to_owned()
    };
    plain(one) == plain(other)
}

/// File được chọn trong câu lệnh `explorer.exe /select,"C:\Kho\a.txt"`. App hay viết dấu nháy ở nhiều
/// chỗ khác nhau: quanh đường dẫn, quanh cả `/select,...`, hoặc không có.
pub fn asked_item(command: &str) -> Option<String> {
    const SWITCH: &str = "/select,";
    // Chỉ đổi chữ A tới Z, nên vị trí trong hai chuỗi trùng nhau.
    let lower = command.to_ascii_lowercase();
    let at = lower.find(SWITCH)?;
    if !lower[..at].contains("explorer") {
        return None;
    }
    first_path(&command[at + SWITCH.len()..])
}

/// Nơi được mở trong câu lệnh `explorer.exe "C:\Kho"`, không kèm lựa chọn nào khác.
pub fn asked_folder(command: &str) -> Option<String> {
    let command = command.trim_start();
    let (program, rest) = match command.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"')?,
        None => command.split_once(' ')?,
    };
    // Chỉ xét tên file: app nằm trong thư mục có chữ "explorer" không phải Explorer.
    let name = program.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
    if !matches!(name.as_str(), "explorer" | "explorer.exe") {
        return None;
    }
    let rest = rest.trim_start();
    (!rest.trim_start_matches('"').starts_with('/')).then(|| first_path(rest))?
}

fn first_path(rest: &str) -> Option<String> {
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('"').unwrap_or(rest);
    // Tên file trên Windows không chứa dấu nháy.
    let path = rest.split('"').next()?.trim().replace('/', r"\");
    (!path.is_empty()).then_some(path)
}

/// `C:\`
pub fn is_drive(path: &Path) -> bool {
    path.to_str().is_some_and(|text| {
        let bytes = text.as_bytes();
        bytes.len() == 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..] == br":\"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goi_ten() {
        assert_eq!(named("THÙNG RÁC"), Some(BIN.into()));
        assert_eq!(named(" this pc "), Some(COMPUTER.into()));
        assert_eq!(
            named("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"),
            Some(COMPUTER.into())
        );
        assert_eq!(named(r"C:\"), None);
        assert_eq!(title(Path::new(BIN)), "Thùng rác");
        assert_eq!(title(Path::new("Kho")), "Kho");
    }

    #[test]
    fn doc_cau_lenh_explorer() {
        let asked = |command: &str| asked_item(command);
        let known = |path: &str| Some(path.to_owned());
        assert_eq!(
            asked(r#""C:\Windows\explorer.exe" /select,"D:\Kho ảnh\a, b.txt""#),
            known(r"D:\Kho ảnh\a, b.txt")
        );
        assert_eq!(
            asked(r#"explorer.exe "/select,D:\Kho ảnh\a.txt""#),
            known(r"D:\Kho ảnh\a.txt")
        );
        assert_eq!(
            asked(r"EXPLORER /n,/Select, D:/Kho/a.txt "),
            known(r"D:\Kho\a.txt")
        );
        assert_eq!(asked(r#"explorer.exe "D:\Kho""#), None);
        assert_eq!(asked("explorer.exe /select,"), None);
        assert_eq!(
            asked_folder(r#""C:\Windows\explorer.exe" "D:\Kho ảnh""#),
            known(r"D:\Kho ảnh")
        );
        assert_eq!(
            asked_folder("explorer shell:MyComputerFolder"),
            known("shell:MyComputerFolder")
        );
        assert_eq!(asked_folder(r"C:\Windows\Explorer.EXE"), None);
        assert_eq!(
            asked_folder(r"C:\Windows\explorer.exe /factory,{75dff2b7} -Embedding"),
            None
        );
        assert_eq!(asked_folder(r#"explorer.exe "/select,D:\a""#), None);
        assert_eq!(asked_folder(r"khac.exe D:\Kho"), None);
        assert_eq!(
            asked_folder(r#""D:\thay explorer\khac.exe" "D:\Kho""#),
            None
        );
        assert_eq!(asked(r"khac.exe /select,D:\Kho\a.txt"), None);
    }

    #[test]
    fn cung_noi() {
        assert!(is_same(Path::new(r"C:\KHO\Ảnh\"), Path::new(r"c:\kho\ảnh")));
        assert!(is_same(Path::new(r"D:\"), Path::new("d:")));
        assert!(!is_same(Path::new(r"C:\Kho"), Path::new(r"C:\Kho 2")));
    }

    #[test]
    fn len_mot_cap() {
        assert_eq!(parent(Path::new(r"C:\")), Some(COMPUTER.into()));
        assert_eq!(parent(Path::new(COMPUTER)), None);
        assert_eq!(parent(Path::new(BIN)), None);
        assert!(!is_drive(Path::new(r"\\may\chung")));
    }
}
