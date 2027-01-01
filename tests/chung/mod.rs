//! Đồ dùng chung cho các bài thử chạm vào ổ đĩa. Chỉ chạy trên máy ảo của GitHub.
#![allow(dead_code)]

use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use qcfile::{
    model::rules::Rules,
    ops::{Ask, Choice, Conflict, Forever, Target, engine::Engine, gate, shell::Shell},
    win::{holders::Holder, verbatim},
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

/// Thư mục mới tạo cho một bài thử; chỉ xóa đúng thư mục đó khi xong.
pub struct Lab(pub PathBuf);

impl Lab {
    pub fn new(name: &str) -> Self {
        // `RUNNER~1` là tên ngắn; lấy tên đầy đủ để so đường dẫn không lệch.
        let temp = fs::canonicalize(env::temp_dir()).unwrap();
        let temp = temp
            .to_str()
            .unwrap()
            .trim_start_matches(r"\\?\")
            .to_owned();
        Self::inside(Path::new(&temp), name)
    }
    pub fn inside(parent: &Path, name: &str) -> Self {
        assert_eq!(
            env::var("QCFILE_MAY_AO").as_deref(),
            Ok("1"),
            "Chỉ chạy trên máy ảo của GitHub"
        );
        assert!(
            env::var_os("QCFILE_DU_LIEU").is_some(),
            "Thiếu QCFILE_DU_LIEU"
        );
        // SAFETY: bật COM cho luồng của bài thử; luồng kết thúc cùng bài thử.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
        let path = parent.join(format!("QCfile-thu-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap(); // Lỗi nếu đã có: không dùng lại thư mục cũ
        Self(path)
    }
    pub fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
    pub fn folder(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(&path).unwrap();
        path
    }
    pub fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    /// Mọi đường dẫn bên trong, kèm nội dung; thư mục có nội dung `None`.
    pub fn list(&self) -> BTreeMap<String, Option<String>> {
        let mut found = BTreeMap::new();
        list_into(&self.0, "", &mut found);
        found
    }
    pub fn engine(&self, answers: Answers) -> Engine<Answers> {
        engine(&[&self.0], answers)
    }
}

/// Engine chạy im lặng, chỉ được sửa trong thư mục thử.
pub fn engine(labs: &[&Path], answers: Answers) -> Engine<Answers> {
    let rules = if let [lab] = labs {
        gate::rules(Some(lab.to_path_buf()))
    } else {
        // Bài thử qua hai ổ: vùng thử chỉ nhận một thư mục, nên chỉ giữ vùng cấm.
        gate::rules(None)
    };
    Engine::new(Shell { owner: None }, rules, answers)
}

pub fn no_rules() -> Rules {
    Rules::default()
}

pub fn list_into(folder: &Path, prefix: &str, found: &mut BTreeMap<String, Option<String>>) {
    for entry in fs::read_dir(verbatim(folder)).unwrap() {
        let entry = entry.unwrap();
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type().unwrap().is_dir() {
            found.insert(name.clone(), None);
            list_into(&entry.path(), &format!("{name}\\"), found);
        } else {
            found.insert(
                name,
                Some(fs::read_to_string(entry.path()).unwrap_or_default()),
            );
        }
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(verbatim(&self.0));
    }
}

pub fn target(path: &Path) -> Target {
    let info = fs::symlink_metadata(verbatim(path)).unwrap();
    Target {
        path: path.to_owned(),
        is_dir: info.is_dir(),
        size: if info.is_dir() { 0 } else { info.file_size() },
        created: info.creation_time(),
        modified: info.last_write_time(),
    }
}

pub fn read(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(verbatim(path.as_ref())).ok()
}

/// Câu trả lời định sẵn, và những gì app đã hỏi.
pub struct Answers {
    pub conflicts: Vec<Choice>,
    pub forever: bool,
    pub stop_progress: bool,
    pub asked: Vec<String>,
    /// Trả lời khi file đang được mở; mặc định là Bỏ qua.
    pub on_locked: Box<dyn FnMut() -> bool>,
    pub holders: Vec<Holder>,
}

impl Answers {
    pub fn new(conflict: Choice) -> Self {
        Self {
            conflicts: vec![conflict],
            forever: false,
            stop_progress: false,
            asked: Vec::new(),
            on_locked: Box::new(|| false),
            holders: Vec::new(),
        }
    }
}

impl Ask for Answers {
    fn conflict(&mut self, conflict: &Conflict) -> (Choice, bool) {
        self.asked.push(format!("trùng {}", conflict.name));
        let choice = self.conflicts[self.asked.len() % self.conflicts.len()];
        (choice, false)
    }
    fn delete_forever(&mut self, what: &Forever) -> bool {
        self.asked
            .push(format!("xóa hẳn {:?} {}", what.why, what.names.join(",")));
        self.forever
    }
    fn locked(&mut self, names: &[String], holders: &[Holder]) -> bool {
        self.asked
            .push(format!("đang mở {names:?} bởi {holders:?}"));
        self.holders = holders.to_vec();
        (self.on_locked)()
    }
    fn progress(&mut self, _: &str, _: u64, _: u64) -> bool {
        !self.stop_progress
    }
}

/// Ổ đĩa ảo do CI tạo.
pub fn disk(name: &str) -> PathBuf {
    let letter = env::var(name).unwrap_or_else(|_| panic!("thiếu {name}"));
    PathBuf::from(format!("{letter}:\\"))
}

/// File ZIP có các phần cho sẵn, như Word và Excel.
pub fn pack(path: &Path, files: &[(&str, &str)]) {
    let mut packed = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, text) in files {
        let options = zip::write::SimpleFileOptions::default();
        packed.start_file(*name, options).unwrap();
        packed.write_all(text.as_bytes()).unwrap();
    }
    packed.finish().unwrap();
}

/// PDF một trang, một dòng chữ.
pub fn pdf(text: &str) -> Vec<u8> {
    let stream = format!("BT /F1 24 Tf 72 700 Td ({text}) Tj ET");
    let parts = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut out = "%PDF-1.4\n".to_owned();
    let mut table = String::new();
    for (index, part) in parts.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{part}\nendobj\n", index + 1);
    }
    let start = out.len();
    out += &format!(
        "xref\n0 6\n0000000000 65535 f \n{table}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n"
    );
    out.into_bytes()
}
