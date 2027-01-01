//! Tìm theo tên, nội dung, ngày, cỡ trong mọi thư mục con. Chỉ đọc, không đi theo junction hay symlink.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::OsString,
    fs,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

use super::{content, read, read_one};
use crate::{
    ask::{
        message::{Hit, query, wide},
        pipe::ask,
        rules,
    },
    model::{
        entry::Entry,
        kept::Kept,
        text::{fold, matches},
        view::View,
    },
    win::{cores, plain},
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

/// Đọc nội dung bằng mấy luồng, và giữ tối đa bao nhiêu file chờ đọc.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// Tính cả luồng gọi.
    pub readers: usize,
    pub waiting: usize,
}

impl Pace {
    /// Hai luồng; máy có từ bốn nhân thật thì ba.
    fn of_this_pc() -> Self {
        Self {
            readers: if cores() >= 4 { 3 } else { 2 },
            waiting: 20_000,
        }
    }
}

/// Tìm các mục nằm sâu hơn `folder` một cấp trở lên; mục nằm ngay trong `folder` thì danh sách đã
/// có, chỉ cần báo mục nào có chữ trong nội dung. Thư mục ở gần được tìm trước.
/// Tìm trong nội dung thì luồng gọi phải bật COM. `skip` là các mục đã hiện, không gửi lại.
/// `kept` là chữ nhớ từ các lần tìm trước trong chính `folder`.
pub fn search(
    folder: &Path,
    view: &View,
    skip: &HashSet<OsString>,
    kept: &Kept,
    stop: &AtomicBool,
    send: &mut dyn FnMut(Part),
) {
    search_at(folder, view, skip, kept, stop, send, Pace::of_this_pc());
}

/// Như `search`, với số luồng chọn sẵn. Luồng gọi đi hết các thư mục trước để mục khớp tên hiện ngay,
/// rồi cùng các luồng phụ đọc nội dung. Chỉ trả về khi mọi luồng đã dừng.
pub fn search_at(
    folder: &Path,
    view: &View,
    skip: &HashSet<OsString>,
    kept: &Kept,
    stop: &AtomicBool,
    send: &mut dyn FnMut(Part),
    pace: Pace,
) {
    let reads_text = view.find.content && view.has_words();
    let (readers, waiting) = if reads_text {
        (pace.readers, pace.waiting)
    } else {
        (1, 1)
    };
    kept.start();
    let (give, take) = mpsc::sync_channel(waiting.max(1));
    let (tell, told) = mpsc::channel();
    let queue = Queue {
        folder,
        query: fold(&view.filter).into(),
        kept,
        take: Mutex::new(take),
        stop,
        is_enough: AtomicBool::new(false),
    };
    let mut hunt = Hunt {
        view,
        skip,
        queue: &queue,
        told,
        send,
        part: Part::default(),
        total: 0,
        sent: Instant::now(),
    };
    let is_done = thread::scope(|scope| {
        for _ in 1..readers {
            let (queue, tell) = (&queue, tell.clone());
            // Không tạo được luồng thì các luồng còn lại đọc hết.
            let _ = thread::Builder::new()
                .name("doc-noi-dung".into())
                .spawn_scoped(scope, move || queue.read_all(&tell));
        }
        drop(tell);
        let result = hunt.run(give, reads_text);
        queue.is_enough.store(true, Ordering::Relaxed);
        result != Err(End::Stopped)
    });
    if is_done {
        hunt.part.is_last = true;
        (hunt.send)(hunt.part);
    }
}

/// Vì sao thôi tìm giữa chừng.
#[derive(Debug, PartialEq, Eq)]
enum End {
    Stopped,
    /// Đã đủ `LIMIT` kết quả.
    Full,
}

/// File chờ xem nội dung, và nó có nằm ngay trong thư mục đang xem không.
type Job = (Entry, bool);
/// File đã xem, kèm câu trả lời của `Queue::has_text`.
type Answer = (Job, Option<bool>);

/// Các file chờ đọc, dùng chung cho mọi luồng.
struct Queue<'a> {
    folder: &'a Path,
    query: Arc<str>,
    kept: &'a Kept,
    take: Mutex<Receiver<Job>>,
    stop: &'a AtomicBool,
    is_enough: AtomicBool,
}

impl Queue<'_> {
    fn is_over(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.is_enough.load(Ordering::Relaxed)
    }

    /// File kế tiếp; chờ nếu chưa có. `None` là hết, hoặc phải dừng.
    fn next(&self) -> Option<Job> {
        let job = self.take.lock().ok()?.recv().ok()?;
        (!self.is_over()).then_some(job)
    }

    /// Như `next` nhưng không chờ.
    fn try_next(&self) -> Option<Job> {
        self.take.try_lock().ok()?.try_recv().ok()
    }

    fn read(&self, job: Job) -> Answer {
        let has_text = self.has_text(&job.0);
        (job, has_text)
    }

    /// Nội dung có đủ các từ cần tìm không. `None` là không đọc được.
    fn has_text(&self, entry: &Entry) -> Option<bool> {
        if let Some(known) = self.kept.answer(entry, &self.query) {
            return Some(known);
        }
        let text = content::folded(&self.folder.join(&entry.name), entry).ok()?;
        let has_text = text.as_ref().is_some_and(|text| matches(text, &self.query));
        self.kept.remember(entry, &self.query, text, has_text);
        Some(has_text)
    }

    /// Việc của một luồng phụ.
    fn read_all(&self, tell: &Sender<Answer>) {
        // SAFETY: bật COM cho luồng này để lấy chữ trong PDF, tắt lại khi xong.
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        while let Some(job) = self.next() {
            if tell.send(self.read(job)).is_err() {
                break;
            }
        }
        if com {
            // SAFETY: đi cặp với lần bật thành công.
            unsafe { CoUninitialize() };
        }
    }
}

/// Việc của luồng gọi: đi thư mục, gom kết quả, gửi đều đều.
struct Hunt<'a> {
    view: &'a View,
    skip: &'a HashSet<OsString>,
    queue: &'a Queue<'a>,
    told: Receiver<Answer>,
    send: &'a mut dyn FnMut(Part),
    part: Part,
    total: usize,
    sent: Instant,
}

impl Hunt<'_> {
    /// `give` bị bỏ khi hàm này xong, nên các luồng phụ không chờ mãi.
    fn run(&mut self, give: SyncSender<Job>, reads_text: bool) -> Result<(), End> {
        self.walk(&give, reads_text)?;
        drop(give);
        if !reads_text {
            return Ok(());
        }
        self.send_now();
        while let Some(job) = self.queue.next() {
            self.look(self.queue.read(job))?;
            self.check()?;
        }
        // Các luồng phụ còn đọc nốt file cuối của mình.
        loop {
            self.check()?;
            match self.told.recv_timeout(PAUSE) {
                Ok(answer) => self.look(answer)?,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }

    fn walk(&mut self, give: &SyncSender<Job>, reads_text: bool) -> Result<(), End> {
        let mut waiting = VecDeque::from([OsString::new()]);
        while let Some(inside) = waiting.pop_front() {
            let is_top = inside.is_empty();
            let Ok(entries) = read(&self.queue.folder.join(&inside)) else {
                self.part.unread += 1;
                continue;
            };
            for entry in entries {
                self.check()?;
                if !entry.is_shown(self.view.show_hidden) {
                    continue;
                }
                let entry = if is_top { entry } else { entry.within(&inside) };
                if entry.is_dir() && !entry.is_link() {
                    waiting.push_back(entry.name.clone());
                }
                let fits = self.view.find.fits(&entry, &self.view.days);
                if fits && matches(&entry.key, &self.queue.query) {
                    self.part.seen += 1;
                    self.keep((entry, is_top))?;
                } else if fits && reads_text && content::may_have_text(&entry) {
                    self.hand_over(give, (entry, is_top))?;
                } else {
                    self.part.seen += 1;
                }
            }
        }
        Ok(())
    }

    /// Đưa file vào hàng chờ. Hàng đầy thì tự đọc bớt.
    fn hand_over(&mut self, give: &SyncSender<Job>, mut job: Job) -> Result<(), End> {
        while let Err(TrySendError::Full(back)) = give.try_send(job) {
            job = back;
            self.check()?;
            match self.queue.try_next() {
                Some(next) => self.look(self.queue.read(next))?,
                None => thread::yield_now(),
            }
        }
        Ok(())
    }

    /// Dừng nếu được bảo dừng; nhận câu trả lời của các luồng phụ; tới lúc thì gửi.
    fn check(&mut self) -> Result<(), End> {
        if self.queue.stop.load(Ordering::Relaxed) {
            return Err(End::Stopped);
        }
        while let Ok(answer) = self.told.try_recv() {
            self.look(answer)?;
        }
        if self.sent.elapsed() > PAUSE {
            self.send_now();
        }
        Ok(())
    }

    fn send_now(&mut self) {
        self.sent = Instant::now();
        (self.send)(self.part.cut());
    }

    fn look(&mut self, ((mut entry, is_top), has_text): Answer) -> Result<(), End> {
        self.part.seen += 1;
        match has_text {
            Some(true) => {
                entry.has_text = true;
                self.keep((entry, is_top))
            }
            Some(false) => Ok(()),
            None => {
                self.part.unopened += 1;
                Ok(())
            }
        }
    }

    fn keep(&mut self, (entry, is_top): Job) -> Result<(), End> {
        if is_top {
            if entry.has_text {
                self.part.inside.push(entry.name);
            }
            return Ok(());
        }
        if !self.skip.contains(&entry.name) {
            self.part.entries.push(entry);
        }
        self.total += 1;
        if self.total == LIMIT {
            self.part.is_cut = true;
            return Err(End::Full);
        }
        Ok(())
    }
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
