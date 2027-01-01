//! Tìm trong thư mục con khi gõ vào ô lọc. Mục ngay trong thư mục hiện liền, mục ở sâu hơn hiện dần.

use std::{
    collections::HashSet,
    ffi::OsString,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use windows::Win32::{
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
    UI::WindowsAndMessaging::{KillTimer, SetTimer},
};

use super::{App, Event, list};
use crate::{
    ask::{pipe, rules},
    list::search::{LIMIT, Part, Quick, quick, search},
    model::{
        entry::Entry,
        format,
        kept::Kept,
        text::fold,
        view::{Find, View},
    },
};

/// Chờ người dùng gõ xong rồi mới đọc ổ đĩa.
const WAIT: Duration = Duration::from_millis(300);
/// Hỏi QCsearch nhẹ hơn nhiều nên chờ ngắn hơn.
const QUICK_WAIT: Duration = Duration::from_millis(50);
/// Vừa sửa file thì QCsearch có thể chưa biết: trong khoảng này không hỏi nó.
const SETTLE: Duration = Duration::from_secs(1);

/// Đồng hồ của cửa sổ chính, báo lúc bỏ chữ đã nhớ.
pub const FORGET: usize = 1;
/// Giữ chữ đã nhớ chừng này từ lần tìm cuối, và chừng này sau khi thôi tìm: xóa hết để gõ chữ khác thì
/// vẫn còn dùng được. Tính bằng mili giây.
const KEEP: u32 = 120_000;
const KEEP_IDLE: u32 = 10_000;

/// Thư mục, chữ cần tìm, các điều kiện, có xem file ẩn không.
type Asked = (PathBuf, String, Find, bool);

fn asked(folder: PathBuf, view: &View) -> Option<Asked> {
    view.is_deep()
        .then(|| (folder, fold(&view.filter), view.find, view.show_hidden))
}

#[derive(Default)]
pub struct Search {
    /// `None` là không tìm.
    asked: Option<Asked>,
    run: u64,
    stop: Arc<AtomicBool>,
    /// Kết quả của lần tìm lại, giữ tới khi xong mới thay để danh sách không nháy.
    quiet: Option<(Vec<Entry>, Vec<OsString>)>,
    has_shown: bool,
    /// File đã đổi nên phải tìm lại ở lần đọc thư mục tới.
    pub again: bool,
    /// Lần cuối thấy file đổi.
    changed: Option<Instant>,
    /// Các mục cần chọn khi lần tìm lại xong.
    pub select: Vec<OsString>,
    /// Chữ của các file trong thư mục này, đã đọc ở các lần tìm trước.
    kept: Option<(PathBuf, Arc<Kept>)>,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl App {
    /// Bắt đầu, bỏ hoặc giữ việc tìm cho khớp với thư mục và chữ đang gõ.
    pub fn update_search(&mut self) {
        let view = self.view();
        let folder = self.folder();
        if self.search.again
            || self
                .search
                .kept
                .as_ref()
                .is_some_and(|kept| kept.0 != folder)
        {
            self.forget_kept();
        }
        let wanted = asked(folder, &view);
        let same = wanted == self.search.asked;
        let again = std::mem::take(&mut self.search.again);
        if again {
            self.search.changed = Some(Instant::now());
        }
        if same && !(again && wanted.is_some()) {
            return;
        }
        self.search.stop.store(true, Ordering::Relaxed);
        self.search.stop = Arc::default();
        self.search.run += 1;
        self.search.has_shown = false;
        self.search.quiet = same.then(Default::default);
        self.search.asked = wanted.clone();
        self.fit_columns();
        let Some((folder, ..)) = wanted else {
            self.search.select.clear();
            self.forget_kept_after(KEEP_IDLE);
            return;
        };
        let kept = if view.find.content {
            let (_, kept) = self
                .search
                .kept
                .get_or_insert_with(|| (folder.clone(), Arc::default()));
            kept.clone()
        } else {
            Arc::default()
        };
        self.forget_kept_after(if view.find.content { KEEP } else { KEEP_IDLE });
        let is_fresh = self
            .search
            .changed
            .is_some_and(|time| time.elapsed() < SETTLE);
        let is_quick = self.settings.quick_find && rules::can_ask(&view, same || is_fresh);
        let (run, stop, mail) = (self.search.run, self.search.stop.clone(), self.mail.clone());
        let _ = thread::Builder::new()
            .name("tim-kiem".into())
            .spawn(move || {
                let start = Instant::now();
                let mut shown = HashSet::new();
                let mut send = |part| {
                    mail.send(Event::Found { run, part });
                };
                if is_quick {
                    thread::sleep(QUICK_WAIT);
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    match quick(&folder, &view, pipe::NAME, &stop, &mut send) {
                        Quick::Whole => return,
                        Quick::Some(names) => shown = names,
                        Quick::No => {}
                    }
                }
                thread::sleep(WAIT.saturating_sub(start.elapsed()));
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                // SAFETY: bật COM cho luồng này để lấy chữ trong PDF, tắt lại khi xong.
                let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
                search(&folder, &view, &shown, &kept, &stop, &mut send);
                if com {
                    // SAFETY: đi cặp với lần bật thành công.
                    unsafe { CoUninitialize() };
                }
            });
    }

    /// Bỏ chữ đã nhớ sau `wait` mili giây, trừ khi có lần tìm khác đặt lại.
    fn forget_kept_after(&self, wait: u32) {
        if self.search.kept.is_some() {
            // SAFETY: đồng hồ của cửa sổ thuộc luồng này.
            unsafe { SetTimer(Some(self.ui.window), FORGET, wait, None) };
        }
    }

    /// Luồng đang tìm còn dùng thì chữ được bỏ khi luồng đó xong.
    pub fn forget_kept(&mut self) {
        if self.search.kept.take().is_some() {
            // SAFETY: đồng hồ của cửa sổ thuộc luồng này; không có thì hàm chỉ báo lỗi.
            let _ = unsafe { KillTimer(Some(self.ui.window), FORGET) };
        }
    }

    pub fn found(&mut self, run: u64, part: Part) {
        // Đang chuyển sang tab hay thư mục khác thì kết quả này không còn đúng chỗ.
        let fits =
            self.search.asked.is_some() && self.search.asked == asked(self.folder(), &self.view());
        if run != self.search.run || !fits {
            return;
        }
        if self.editing.is_some() {
            // Thay danh sách lúc này sẽ đóng ô đang gõ tên: tìm lại sau khi gõ xong.
            self.search.stop.store(true, Ordering::Relaxed);
            self.search.run += 1;
            self.search.again = true;
            self.stale = true;
            return;
        }
        let view = self.view();
        let is_quiet = self.search.quiet.is_some();
        if let Some(kept) = &mut self.search.quiet {
            kept.0.extend(part.entries);
            kept.1.extend(part.inside);
            if part.is_last {
                let (entries, inside) = std::mem::take(kept);
                let select = std::mem::take(&mut self.search.select);
                list::show_found(self.ui, entries, inside, false, &view, &select);
                self.search.quiet = None;
            }
        } else {
            let first = !std::mem::replace(&mut self.search.has_shown, true);
            if first || !part.entries.is_empty() || !part.inside.is_empty() {
                list::show_found(self.ui, part.entries, part.inside, !first, &view, &[]);
            }
        }
        if part.is_last {
            self.forget_kept_after(KEEP);
            self.read_details();
        }
        if is_quiet || self.busy > 0 {
            return self.show_status(); // Giữ lời báo của việc vừa làm, ví dụ "Ctrl+Z để hoàn tác".
        }
        let seen = format::count(part.seen);
        let mut text = if part.is_cut {
            format!(
                "Chỉ hiện {} kết quả đầu trong thư mục con, hãy gõ thêm chữ.",
                format::count(LIMIT as u64)
            )
        } else if part.is_last && part.is_indexed {
            "Đã tìm xong trong mọi thư mục con (QCsearch).".to_owned()
        } else if part.is_last {
            format!("Đã tìm xong trong mọi thư mục con ({seen} mục).")
        } else {
            format!("Đang tìm trong thư mục con, đã xem {seen} mục. Esc để dừng.")
        };
        if part.is_last && part.unread > 0 {
            text += &format!(
                " Windows không cho đọc {} thư mục.",
                format::count(part.unread)
            );
        }
        if part.is_last && part.unopened > 0 {
            text += &format!(
                " Không đọc được bên trong {} file.",
                format::count(part.unopened)
            );
        }
        let limits = view.find.describe();
        if !limits.is_empty() {
            text = format!("Điều kiện: {limits}. {text}");
        }
        self.say(text);
    }
}
