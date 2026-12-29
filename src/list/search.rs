//! Tìm theo tên, nội dung, ngày, cỡ trong mọi thư mục con. Chỉ đọc, không đi theo junction hay symlink.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::OsString,
    fs,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use super::{content, read, read_one};
use crate::{
    ask::{
        message::{Hit, query, wide},
        pipe::ask,
        rules,
    },
    model::{
        entry::Entry,
        text::{fold, matches},
        view::View,
    },
    win::plain,
};

/// Quá số này thì dừng: danh sách dài hơn không ai xem hết.
pub const LIMIT: usize = 10_000;
const PAUSE: Duration = Duration::from_millis(250);
/// Cả lượt hỏi QCsearch không được lâu hơn.
const ASKING: Duration = Duration::from_millis(500);
const SLASH: u16 = b'\\' as u16;

/// Một phần kết quả, gửi đều đều trong lúc tìm.
#[derive(Debug, Default)]
pub struct Part {
    pub entries: Vec<Entry>,
    /// Mục nằm ngay trong thư mục, tên không khớp nhưng nội dung có chữ cần tìm.
    pub inside: Vec<OsString>,
    /// Số mục đã xem tới lúc này.
    pub seen: u64,
    pub is_last: bool,
    /// Có quá nhiều kết quả nên không tìm hết.
    pub is_cut: bool,
    /// Số thư mục Windows không cho đọc.
    pub unread: u64,
    /// Số file có thể có chữ cần tìm mà không mở được.
    pub unopened: u64,
    /// Lấy từ QCsearch, không đi từng thư mục.
    pub is_indexed: bool,
}

/// QCsearch trả lời được tới đâu.
#[derive(Debug, PartialEq, Eq)]
pub enum Quick {
    /// Đủ mọi mục, không cần đi thư mục nữa.
    Whole,
    /// Mới có các mục này, còn phải đi thư mục.
    Some(HashSet<OsString>),
    No,
}

/// Như `search` nhưng hỏi QCsearch qua `pipe`, và hỏi lại Windows từng mục: cái gì không còn, đang ẩn,
/// hay nằm sau junction thì bỏ, để kết quả giống hệt khi đi từng thư mục.
/// Chỉ gọi khi `rules::can_ask`.
pub fn quick(
    folder: &Path,
    view: &View,
    pipe: &str,
    stop: &AtomicBool,
    send: &mut dyn FnMut(Part),
) -> Quick {
    // QCsearch chỉ biết đường dẫn thật, không biết ổ ảo hay junction.
    let real = fs::canonicalize(folder).map(|path| plain(&path));
    let Some(real) = real.as_ref().ok().and_then(|path| path.to_str()) else {
        return Quick::No;
    };
    let letter = match real.as_bytes() {
        [letter, b':', b'\\', ..] => char::from(letter.to_ascii_uppercase()),
        _ => return Quick::No,
    };
    let words = fold(&view.filter);
    let until = Instant::now() + ASKING;
    let Some(reply) = ask(pipe, &query(&words, real), stop, until) else {
        return Quick::No;
    };
    if !reply.ready.contains(&letter) {
        return Quick::No;
    }
    let mut is_whole = rules::is_whole(reply.total, reply.hits.len(), &reply.excluded, real);
    let mut found = Found {
        folder,
        real: real.encode_utf16().collect(),
        show_hidden: view.show_hidden,
        places: HashMap::new(),
    };
    let mut names = HashSet::new();
    let mut entries = Vec::new();
    for hit in &reply.hits {
        if stop.load(Ordering::Relaxed) {
            return Quick::No;
        }
        match found.entry(hit) {
            Ok(Some(entry)) if matches(&entry.key, &words) => {
                if names.insert(entry.name.clone()) {
                    entries.push(entry);
                }
            }
            Ok(_) => {}
            Err(Odd) => is_whole = false,
        }
    }
    if is_whole || !entries.is_empty() {
        send(Part {
            entries,
            is_last: is_whole,
            is_indexed: true,
            ..Part::default()
        });
    }
    if is_whole {
        Quick::Whole
    } else {
        Quick::Some(names)
    }
}

/// Đường dẫn không hiểu được.
struct Odd;

struct Found<'a> {
    folder: &'a Path,
    /// Đường dẫn thật của `folder`.
    real: Vec<u16>,
    show_hidden: bool,
    /// Các thư mục con đã hỏi Windows, và tên đúng của chúng. `None` là không được đi vào.
    places: HashMap<Vec<u16>, Option<OsString>>,
}

impl Found<'_> {
    /// Mục này theo lời Windows. `None` là không hiện.
    fn entry(&mut self, hit: &Hit) -> Result<Option<Entry>, Odd> {
        let path = wide(&hit.path).ok_or(Odd)?;
        // QCsearch bỏ dấu cả đường dẫn: hỏi `Kho` thì có cả `Khổ`.
        let Some(start) = rules::inside(&path, &self.real) else {
            return Ok(None);
        };
        let inner = &path[start..];
        if !inner.split(|unit| *unit == SLASH).all(rules::is_name) {
            return Err(Odd);
        }
        // Mục nằm ngay trong thư mục đang xem thì danh sách đã có.
        let Some(at) = inner.iter().rposition(|unit| *unit == SLASH) else {
            return Ok(None);
        };
        let Some(place) = self.place(&inner[..at]) else {
            return Ok(None);
        };
        Ok(self
            .ask_windows(&place, &inner[at + 1..])
            .map(|entry| entry.within(&place)))
    }

    /// Tên đúng của một thư mục con, nếu đi từng thư mục thì có vào nó.
    fn place(&mut self, inner: &[u16]) -> Option<OsString> {
        if let Some(known) = self.places.get(inner) {
            return known.clone();
        }
        let (parent, name) = match inner.iter().rposition(|unit| *unit == SLASH) {
            Some(at) => (self.place(&inner[..at]), &inner[at + 1..]),
            None => (Some(OsString::new()), inner),
        };
        let place = parent.and_then(|parent| {
            let entry = self.ask_windows(&parent, name)?;
            if !entry.is_dir() || entry.is_link() {
                return None;
            }
            Some(if parent.is_empty() {
                entry.name
            } else {
                entry.within(&parent).name
            })
        });
        self.places.insert(inner.to_vec(), place.clone());
        place
    }

    fn ask_windows(&self, place: &OsString, name: &[u16]) -> Option<Entry> {
        let path = self.folder.join(place).join(OsString::from_wide(name));
        let entry = read_one(&path)?;
        // Windows cũng nhận tên ngắn kiểu `HOADON~1.PDF`: chỉ nhận đúng tên thật.
        let real: Vec<u16> = entry.name.encode_wide().collect();
        (rules::is_same(&real, name) && entry.is_shown(self.show_hidden)).then_some(entry)
    }
}

/// Tìm các mục nằm sâu hơn `folder` một cấp trở lên; mục nằm ngay trong `folder` thì danh sách đã
/// có, chỉ cần báo mục nào có chữ trong nội dung. Thư mục ở gần được tìm trước.
/// Tìm trong nội dung thì luồng gọi phải bật COM. `skip` là các mục đã hiện, không gửi lại.
pub fn search(
    folder: &Path,
    view: &View,
    skip: &HashSet<OsString>,
    stop: &AtomicBool,
    send: &mut dyn FnMut(Part),
) {
    let query = fold(&view.filter);
    let reads_text = view.find.content && view.has_words();
    let mut part = Part::default();
    let mut total = 0;
    let mut sent = Instant::now();
    let mut waiting = VecDeque::from([OsString::new()]);
    while let Some(inside) = waiting.pop_front() {
        let is_top = inside.is_empty();
        let entries = match read(&folder.join(&inside)) {
            Ok(entries) => entries,
            Err(_) => {
                part.unread += 1;
                continue;
            }
        };
        for entry in entries {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if sent.elapsed() > PAUSE {
                sent = Instant::now();
                send(part.cut());
            }
            if !entry.is_shown(view.show_hidden) {
                continue;
            }
            part.seen += 1;
            let mut entry = if is_top { entry } else { entry.within(&inside) };
            if entry.is_dir() && !entry.is_link() {
                waiting.push_back(entry.name.clone());
            }
            if !view.find.fits(&entry, &view.days) {
                continue;
            }
            if !matches(&entry.key, &query) {
                if !reads_text {
                    continue;
                }
                match content::contains(&folder.join(&entry.name), &entry, &query) {
                    Some(true) => entry.has_text = true,
                    Some(false) => continue,
                    None => {
                        part.unopened += 1;
                        continue;
                    }
                }
            }
            if is_top {
                if entry.has_text {
                    part.inside.push(entry.name);
                }
                continue;
            }
            if !skip.contains(&entry.name) {
                part.entries.push(entry);
            }
            total += 1;
            if total == LIMIT {
                part.is_cut = true;
                waiting.clear();
                break;
            }
        }
    }
    part.is_last = true;
    send(part);
}

impl Part {
    /// Lấy phần đã tìm được để gửi đi, giữ lại các số đếm.
    fn cut(&mut self) -> Self {
        let next = Self {
            seen: self.seen,
            unread: self.unread,
            unopened: self.unopened,
            is_cut: self.is_cut,
            ..Self::default()
        };
        std::mem::replace(self, next)
    }
}
