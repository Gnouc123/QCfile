//! Chữ của các file vừa đọc, chỉ giữ trong RAM lúc đang tìm trong nội dung, để gõ thêm hay bớt chữ thì
//! không phải đọc lại mọi file. Không ghi ra ổ đĩa.

use std::{
    collections::HashMap,
    ffi::OsString,
    ops::Range,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use super::{entry::Entry, text::matches};

/// Chữ nằm trong các khối 1 MB. Khối lớn thì Windows cấp riêng và lấy lại ngay khi bỏ; giữ từng đoạn nhỏ
/// thì bỏ rồi RAM vẫn không về. File có nhiều chữ hơn một khối thì không giữ chữ.
const BLOCK: usize = 1 << 20;
/// Tổng cộng 24 MB chữ. Phần ghi nhớ về từng file tốn thêm tối đa chừng 8 MB.
const BLOCKS: usize = 24;
const FILES: usize = 40_000;

/// Dùng cho đúng một thư mục đang xem: tên file trong `Entry` là đường đi từ thư mục đó.
#[derive(Default)]
pub struct Kept(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    files: HashMap<OsString, File>,
    blocks: Vec<Option<Block>>,
    /// Lần tìm mới nhất.
    turn: u64,
    /// Lần tìm gần nhất đã bỏ chữ cũ để lấy chỗ.
    swept: u64,
}

struct Block {
    text: String,
    /// Lần tìm gần nhất còn dùng tới.
    turn: u64,
}

struct File {
    size: u64,
    modified: u64,
    /// Khối và chỗ chứa chữ, đã bỏ dấu.
    text: Option<(usize, Range<usize>)>,
    /// Câu tìm gần đây mà file này có, và câu mà nó không có.
    yes: Option<Arc<str>>,
    no: Option<Arc<str>>,
}

/// File có đủ các từ của `strong` thì chắc chắn có đủ các từ của `weak`.
fn implies(strong: &str, weak: &str) -> bool {
    weak.split_whitespace()
        .all(|word| strong.split_whitespace().any(|long| long.contains(word)))
}

/// Mốc FILETIME ngay lúc này.
fn now() -> u64 {
    const FROM_1601: u64 = 11_644_473_600;
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (time.as_secs() + FROM_1601) * 10_000_000 + u64::from(time.subsec_nanos() / 100)
}

/// File vừa sửa xong có thể sửa tiếp mà giờ không đổi (ổ FAT chỉ ghi tới 2 giây): chưa nhớ vội.
fn is_settled(entry: &Entry) -> bool {
    entry.modified.saturating_add(3 * 10_000_000) < now()
}

impl Kept {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Bắt đầu một lần tìm.
    pub fn start(&self) {
        self.inner().turn += 1;
    }

    /// File này có đủ các từ trong `query` không, nếu biết mà không cần đọc.
    pub fn answer(&self, entry: &Entry, query: &str) -> Option<bool> {
        let inner = &mut *self.inner();
        let file = inner.files.get(&entry.name)?;
        if (file.size, file.modified) != (entry.size, entry.modified) {
            return None;
        }
        let mut block = None;
        if let Some((at, range)) = &file.text
            && let Some(known) = &mut inner.blocks[*at]
        {
            known.turn = inner.turn;
            block = known.text.get(range.clone());
        }
        if file.yes.as_ref().is_some_and(|yes| implies(yes, query)) {
            return Some(true);
        }
        if file.no.as_ref().is_some_and(|no| implies(query, no)) {
            return Some(false);
        }
        Some(matches(block?, query))
    }

    /// Nhớ chữ (đã bỏ dấu) của một file vừa đọc và câu trả lời của nó. `None` là file không có chữ.
    pub fn remember(&self, entry: &Entry, query: &Arc<str>, text: Option<String>, has_text: bool) {
        if !is_settled(entry) {
            return;
        }
        let inner = &mut *self.inner();
        if !inner.files.contains_key(&entry.name) && inner.files.len() >= FILES {
            return;
        }
        let file = inner
            .files
            .entry(entry.name.clone())
            .or_insert_with(|| File::new(entry));
        if (file.size, file.modified) != (entry.size, entry.modified) {
            *file = File::new(entry); // Chữ cũ nằm lại trong khối tới khi bỏ cả khối.
        }
        let Some(text) = text else {
            file.no = Some("".into()); // Không có chữ thì câu nào cũng không có.
            return;
        };
        if has_text {
            file.yes = Some(query.clone());
        } else if !file.no.as_ref().is_some_and(|no| implies(query, no)) {
            file.no = Some(query.clone());
        }
        if file.text.is_none() {
            let place = inner.store(&text);
            if let Some(file) = inner.files.get_mut(&entry.name) {
                file.text = place;
            }
        }
    }

    /// Số byte RAM đang giữ cho chữ.
    pub fn bytes(&self) -> usize {
        self.inner().blocks.iter().flatten().count() * BLOCK
    }
}

impl Inner {
    /// Chép chữ vào một khối còn chỗ. `None` là đã đầy.
    fn store(&mut self, text: &str) -> Option<(usize, Range<usize>)> {
        if text.len() > BLOCK {
            return None;
        }
        let at = match self.room(text.len()) {
            Some(at) => at,
            None if self.swept != self.turn => {
                self.swept = self.turn;
                self.sweep();
                self.room(text.len())?
            }
            // Đầy bằng chữ của chính lần tìm này thì thôi, không bỏ cái này để giữ cái kia: lần sau
            // lại đọc theo đúng thứ tự cũ, bỏ cái cũ nhất thì cái nào cũng bị bỏ ngay trước khi cần.
            None => return None,
        };
        let block = self.blocks[at].get_or_insert_with(|| Block {
            text: String::with_capacity(BLOCK),
            turn: 0,
        });
        block.turn = self.turn;
        let start = block.text.len();
        block.text += text;
        Some((at, start..block.text.len()))
    }

    /// Khối còn đủ chỗ, hoặc chỗ cho một khối mới.
    fn room(&mut self, length: usize) -> Option<usize> {
        let fits = |block: &Option<Block>| {
            block
                .as_ref()
                .is_none_or(|block| block.text.len() + length <= BLOCK)
        };
        let found = self.blocks.iter().position(fits);
        if found.is_none() && self.blocks.len() < BLOCKS {
            self.blocks.push(None);
            return Some(self.blocks.len() - 1);
        }
        found
    }

    /// Bỏ các khối mà lần tìm này chưa dùng tới.
    fn sweep(&mut self) {
        for block in &mut self.blocks {
            if block.as_ref().is_some_and(|block| block.turn != self.turn) {
                *block = None;
            }
        }
        for file in self.files.values_mut() {
            if file
                .text
                .as_ref()
                .is_some_and(|(at, _)| self.blocks[*at].is_none())
            {
                file.text = None;
            }
        }
    }
}

impl File {
    fn new(entry: &Entry) -> Self {
        Self {
            size: entry.size,
            modified: entry.modified,
            text: None,
            yes: None,
            no: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64, modified: u64) -> Entry {
        Entry::new(name.into(), 0, size, 0, modified)
    }

    fn remember(kept: &Kept, entry: &Entry, query: &str, text: &str) {
        let has_text = matches(text, query);
        kept.remember(entry, &query.into(), Some(text.to_owned()), has_text);
    }

    #[test]
    fn nho_chu() {
        let kept = Kept::default();
        kept.start();
        let one = file("a.txt", 5, 100);
        assert_eq!(kept.answer(&one, "hoa"), None);
        remember(&kept, &one, "hoa", "hoa don so 5");
        for (query, found) in [
            ("hoa", true),
            ("hoa don", true),
            ("hoa x", false),
            ("so", true),
        ] {
            assert_eq!(kept.answer(&one, query), Some(found), "{query}");
        }
        // Đổi cỡ hoặc giờ sửa thì phải đọc lại.
        assert_eq!(kept.answer(&file("a.txt", 6, 100), "hoa"), None);
        assert_eq!(kept.answer(&file("a.txt", 5, 101), "hoa"), None);
        let new = file("a.txt", 5, 101);
        remember(&kept, &new, "hoa", "phieu");
        assert_eq!(kept.answer(&new, "hoa"), Some(false));
        assert_eq!(kept.answer(&new, "phieu"), Some(true));
        assert_eq!(kept.bytes(), BLOCK);
    }

    #[test]
    fn nho_cau_tra_loi_khi_chu_qua_dai() {
        let kept = Kept::default();
        kept.start();
        let long = "hoa don ".repeat(BLOCK / 8 + 1);
        let one = file("a.txt", 5, 100);
        remember(&kept, &one, "hoa don", &long);
        assert_eq!(kept.bytes(), 0);
        assert_eq!(kept.answer(&one, "hoa"), Some(true), "bớt chữ");
        assert_eq!(kept.answer(&one, "on ho"), Some(true));
        assert_eq!(kept.answer(&one, "hoa dong"), None, "thêm chữ: phải đọc");
        remember(&kept, &one, "xa", &long);
        remember(&kept, &one, "xang", &long);
        assert_eq!(kept.answer(&one, "xa hoa"), Some(false), "thêm chữ");
        assert_eq!(kept.answer(&one, "x"), None, "bớt chữ: phải đọc");
        // File không có chữ.
        let two = file("b", 5, 100);
        kept.remember(&two, &"hoa".into(), None, false);
        assert_eq!(kept.answer(&two, "gi cung duoc"), Some(false));
    }

    #[test]
    fn file_vua_sua_thi_chua_nho() {
        let kept = Kept::default();
        let fresh = file("a.txt", 5, now());
        remember(&kept, &fresh, "hoa", "hoa");
        assert_eq!(kept.answer(&fresh, "hoa"), None);
    }

    #[test]
    fn day_thi_khong_day_nhau_ra() {
        let kept = Kept::default();
        let text = "x".repeat(BLOCK / 2 + 1);
        let files: Vec<Entry> = (0..40).map(|n| file(&n.to_string(), 5, 100)).collect();
        for _ in 0..2 {
            kept.start();
            for file in &files {
                if kept.answer(file, "y").is_none() {
                    remember(&kept, file, "y", &text);
                }
            }
            assert_eq!(kept.bytes(), BLOCKS * BLOCK);
        }
        // Lần tìm khác, không đụng tới các file cũ: bỏ chúng để lấy chỗ.
        kept.start();
        let other = file("khac", 5, 100);
        remember(&kept, &other, "y", &text);
        assert_eq!(kept.bytes(), BLOCK);
        assert_eq!(kept.answer(&other, "x"), Some(true));
    }
}
