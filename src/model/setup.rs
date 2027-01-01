//! Các dòng registry của việc cài đặt và thay File Explorer. Chỉ ghi phần của người dùng này (HKCU).
//! `cai-dat/Thay Explorer.cmd` ghi đúng các dòng này; bài thử ở dưới so hai bên.

use std::path::{Path, PathBuf};

use super::place;

const CLASSES: &str = r"Software\Classes";
pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\QCfile";
pub const NAME: &str = "QCfile";

/// Các loại nơi chốn, và chữ đưa cho `--mo`.
const PLACES: [(&str, &str); 4] = [
    ("Directory", "%1"),
    ("Drive", "%1"),
    (
        r"CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
        "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
    ),
    (
        r"CLSID\{645FF040-5081-101B-9F08-00AA002F954E}",
        "::{645FF040-5081-101B-9F08-00AA002F954E}",
    ),
];
/// Win+E.
const NEW_WINDOW: &str = r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow";

/// Một giá trị chữ: khóa, tên (`None` là giá trị mặc định), chữ.
#[derive(Debug, PartialEq, Eq)]
pub struct Value {
    pub key: String,
    pub name: Option<&'static str>,
    pub text: String,
}

/// Những gì phải ghi để thư mục, ổ đĩa, This PC, Thùng rác, Win+E mở bằng `exe`.
pub fn replacing(exe: &str) -> Vec<Value> {
    let value = |key: String, name, text: String| Value { key, name, text };
    let mut list = Vec::new();
    for (class, what) in PLACES {
        let shell = format!(r"{CLASSES}\{class}\shell");
        let command = format!(r"{shell}\open\command");
        list.push(value(shell, None, "open".into()));
        list.push(value(command, None, format!("\"{exe}\" --mo \"{what}\"")));
    }
    let command = format!(r"{CLASSES}\{NEW_WINDOW}\command");
    list.push(value(command.clone(), None, format!("\"{exe}\"")));
    list.push(value(command, Some("DelegateExecute"), String::new()));
    list.push(value(RUN.into(), Some(NAME), format!("\"{exe}\" --canh")));
    list
}

/// Trả về File Explorer: các khóa phải xóa cả nhánh, và các khóa chỉ bỏ giá trị mặc định.
pub fn giving_back() -> (Vec<String>, Vec<String>) {
    let shell = |class: &str| format!(r"{CLASSES}\{class}\shell");
    let mut trees: Vec<String> = PLACES
        .iter()
        .map(|(class, _)| format!(r"{}\open", shell(class)))
        .collect();
    trees.push(format!(r"{CLASSES}\{NEW_WINDOW}"));
    (
        trees,
        PLACES.iter().map(|(class, _)| shell(class)).collect(),
    )
}

/// Khóa cho biết thư mục đang mở bằng app nào.
pub fn open_command() -> String {
    format!(r"{CLASSES}\Directory\shell\open\command")
}

/// File chạy trong câu lệnh `"C:\...\qcfile.exe" --mo "%1"`. `None` là không phải QCfile.
pub fn exe_of(command: &str) -> Option<PathBuf> {
    let (exe, _) = command.strip_prefix('"')?.split_once('"')?;
    let name = exe.rsplit('\\').next()?;
    name.eq_ignore_ascii_case("qcfile.exe").then(|| exe.into())
}

/// `1.10.0` mới hơn `1.9.2`. Chữ lạ thì coi là cũ nhất.
pub fn is_newer(one: &str, other: &str) -> bool {
    let parts = |text: &str| -> Vec<u32> {
        text.split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect()
    };
    parts(one) > parts(other)
}

/// Mở app từ file mới tải về thì có nên hỏi cập nhật không. `installed` là bản đã cài; `replacing` là
/// file đang thay File Explorer.
pub fn should_offer(
    own: &Path,
    version: &str,
    installed: Option<(&Path, &str)>,
    replacing: Option<&Path>,
) -> bool {
    match (installed, replacing) {
        (Some((exe, old)), _) => !place::is_same(exe, own) && is_newer(version, old),
        (None, Some(exe)) => !place::is_same(exe, own),
        (None, None) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn script(name: &str) -> String {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("cai-dat");
        std::fs::read_to_string(folder.join(name)).unwrap()
    }

    #[test]
    fn giong_thay_explorer_cmd() {
        let wanted: BTreeSet<String> = script("Thay Explorer.cmd")
            .lines()
            .filter(|line| line.starts_with("reg add"))
            .map(|line| line.split(" /f").next().unwrap().to_owned())
            .collect();
        let made: BTreeSet<String> = replacing("%QC%")
            .iter()
            .map(|value| {
                let name = value.name.map_or("/ve".into(), |name| format!("/v {name}"));
                let text = value.text.replace('"', "\\\"").replace("%1", "%%1");
                let text = match &*text {
                    "open" => text,
                    _ => format!("\"{text}\""),
                };
                format!("reg add \"HKCU\\{}\" {name} /d {text}", value.key)
            })
            .collect();
        assert_eq!(made, wanted);
    }

    #[test]
    fn giong_tra_ve_explorer_cmd() {
        let wanted: BTreeSet<String> = script("Tra ve Explorer.cmd")
            .lines()
            .filter(|line| line.starts_with("reg delete"))
            .map(|line| line.split(" /f").next().unwrap().to_owned())
            .collect();
        let (trees, defaults) = giving_back();
        let mut made: BTreeSet<String> = trees
            .iter()
            .map(|key| format!("reg delete \"HKCU\\{key}\""))
            .collect();
        made.extend(
            defaults
                .iter()
                .map(|key| format!("reg delete \"HKCU\\{key}\" /ve")),
        );
        made.insert(format!("reg delete \"HKCU\\{RUN}\" /v {NAME}"));
        assert_eq!(made, wanted);
    }

    #[test]
    fn file_trong_cau_lenh() {
        let exe = |text| exe_of(text).map(|path| path.to_string_lossy().into_owned());
        assert_eq!(
            exe(r#""C:\QC file\QCfile.exe" --mo "%1""#).as_deref(),
            Some(r"C:\QC file\QCfile.exe")
        );
        assert_eq!(exe(r#""C:\khac.exe" "%1""#), None);
        assert_eq!(exe("explorer.exe"), None);
    }

    #[test]
    fn khi_nao_hoi_cap_nhat() {
        assert!(is_newer("1.12.0", "1.9.3") && !is_newer("1.12.0", "1.12.0"));
        let (own, fixed) = (
            Path::new(r"D:\Tai ve\qcfile.exe"),
            Path::new(r"C:\P\qcfile.exe"),
        );
        let offer =
            |own, old, replacing| should_offer(own, "1.12.0", Some((fixed, old)), replacing);
        assert!(offer(own, "1.11.0", None));
        assert!(!offer(own, "1.12.0", Some(fixed)) && !offer(own, "1.13.0", None));
        assert!(!offer(Path::new(r"c:\p\QCFILE.exe"), "1.11.0", None));
        // Bản cài bằng tay từ trước, chỉ biết nó đang thay File Explorer.
        assert!(should_offer(own, "1.12.0", None, Some(fixed)));
        assert!(!should_offer(own, "1.12.0", None, Some(own)));
        assert!(!should_offer(own, "1.12.0", None, None));
    }
}
