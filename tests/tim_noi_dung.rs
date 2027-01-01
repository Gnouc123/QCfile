//! Tìm trong nội dung bằng nhiều luồng phải ra đúng như đọc lần lượt từng file (PLAN.md, B11). Chỉ
//! chạy trên máy ảo của GitHub.
#![cfg(windows)]

mod chung;

use std::{
    collections::{BTreeSet, HashSet, VecDeque},
    ffi::OsString,
    fs,
    os::windows::fs::OpenOptionsExt,
    path::Path,
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use chung::{Lab, pack, pdf};
use qcfile::{
    list::{
        content, read,
        search::{LIMIT, Pace, search, search_at},
    },
    model::{
        kept::Kept,
        text::{fold, matches},
        view::{Find, View},
    },
};

fn view(filter: &str, show_hidden: bool) -> View {
    View {
        filter: filter.into(),
        find: Find {
            content: true,
            ..Find::default()
        },
        show_hidden,
        ..View::default()
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Found {
    /// Tên, và có chữ trong nội dung không.
    deep: BTreeSet<(OsString, bool)>,
    inside: BTreeSet<OsString>,
    seen: u64,
    unopened: u64,
    is_cut: bool,
}

/// Cách của bản 1.11.0: một luồng, đọc lần lượt.
fn one_by_one(folder: &Path, view: &View) -> Found {
    let query = fold(&view.filter);
    let mut found = Found::default();
    let mut waiting = VecDeque::from([OsString::new()]);
    while let Some(place) = waiting.pop_front() {
        for entry in read(&folder.join(&place)).unwrap() {
            if !entry.is_shown(view.show_hidden) {
                continue;
            }
            found.seen += 1;
            let is_top = place.is_empty();
            let entry = if is_top { entry } else { entry.within(&place) };
            if entry.is_dir() && !entry.is_link() {
                waiting.push_back(entry.name.clone());
            }
            let has_text = if matches(&entry.key, &query) {
                false
            } else {
                match content::folded(&folder.join(&entry.name), &entry) {
                    Ok(Some(text)) if matches(&text, &query) => true,
                    Ok(_) => continue,
                    Err(_) => {
                        found.unopened += 1;
                        continue;
                    }
                }
            };
            if !is_top {
                found.deep.insert((entry.name, has_text));
            } else if has_text {
                found.inside.insert(entry.name);
            }
        }
    }
    found
}

struct Times {
    /// Lúc mục khớp tên cuối cùng hiện ra.
    names: Duration,
    all: Duration,
}

/// Tìm bằng cách mới. Mỗi mục chỉ được gửi một lần, và chỉ báo xong một lần.
fn threaded(folder: &Path, view: &View, pace: Pace) -> (Found, Times) {
    again(folder, view, pace, &Kept::default())
}

/// Như `threaded`, với chữ đã nhớ từ các lần trước.
fn again(folder: &Path, view: &View, pace: Pace, kept: &Kept) -> (Found, Times) {
    let start = Instant::now();
    let mut found = Found::default();
    let mut names = Duration::ZERO;
    let mut is_done = false;
    let (skip, stop) = (HashSet::new(), AtomicBool::new(false));
    search_at(
        folder,
        view,
        &skip,
        kept,
        &stop,
        &mut |part| {
            assert!(!is_done, "đã báo xong thì không gửi nữa");
            is_done = part.is_last;
            (found.seen, found.unopened) = (part.seen, part.unopened);
            found.is_cut = part.is_cut;
            for entry in part.entries {
                if !entry.has_text {
                    names = start.elapsed();
                }
                assert!(found.deep.insert((entry.name, entry.has_text)));
            }
            for name in part.inside {
                assert!(found.inside.insert(name));
            }
        },
        pace,
    );
    assert!(is_done);
    let all = start.elapsed();
    (found, Times { names, all })
}

fn pace(readers: usize, waiting: usize) -> Pace {
    Pace { readers, waiting }
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn giong_het_doc_lan_luot() {
    let lab = Lab::new("noi-dung-giong");
    lab.file("ngay day.txt", "Hóa đơn tháng Ba");
    lab.file("Hóa đơn ngoài.txt", "x");
    for number in 0..40 {
        let text = ["Hóa đơn số", "HOA DON", "phiếu nhập", "Ho\u{301}a đơn"][number % 4];
        lab.file(&format!(r"Kho\{}\ghi {number}.txt", number % 7), text);
        lab.file(&format!(r"Kho\{}\Hóa đơn {number}.txt", number % 5), "tên");
        pack(
            &lab.at(&format!(r"Kho\{}\thư {number}.docx", number % 7)),
            &[("word/document.xml", &format!("<w:t>{text}</w:t>"))],
        );
    }
    // File hỏng; file Office có mật khẩu không phải ZIP mà là một kho kiểu cũ; file đang bị khóa.
    fs::write(lab.at(r"Kho\1\hong.docx"), b"PK\x03\x04 hong").unwrap();
    fs::write(lab.at(r"Kho\1\hong.pdf"), b"%PDF-1.4 hong").unwrap();
    let locked = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 hoa don";
    fs::write(lab.at(r"Kho\2\mat khau.xlsx"), locked).unwrap();
    let held = lab.file(r"Kho\3\bi khoa.txt", "Hóa đơn");
    let _held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(held)
        .unwrap();
    let hidden = lab.file(r"Kho\3\an.txt", "Hóa đơn");
    let result = Command::new("attrib").arg("+h").arg(hidden).status();
    assert!(result.unwrap().success());

    for query in ["hóa đơn", "hoa don", "PHIEU", "ghi", "khong co dau"] {
        for show_hidden in [false, true] {
            let view = view(query, show_hidden);
            let old = one_by_one(&lab.0, &view);
            // Hàng chờ 1 file: luồng đi thư mục phải tự đọc bớt.
            for pace in [pace(1, 1), pace(2, 1), pace(2, 20_000), pace(3, 5)] {
                for _ in 0..5 {
                    assert_eq!(threaded(&lab.0, &view, pace).0, old, "{query} {pace:?}");
                }
            }
            if query == "hoa don" {
                assert_eq!(old.unopened, 4, "{old:?}");
                assert_eq!(old.deep.len(), 100 + usize::from(show_hidden));
                assert_eq!(old.inside.len(), 1);
            }
        }
    }
}

/// Nhiều PDF cùng lúc: bộ lấy chữ của Windows phải chạy được trên từng luồng.
#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn nhieu_pdf_cung_luc() {
    let lab = Lab::new("noi-dung-pdf");
    lab.folder("Kho");
    for number in 0..60 {
        let text = ["hoa don", "phieu nhap"][number % 2];
        let path = lab.at(&format!(r"Kho\in {number}.pdf"));
        fs::write(path, pdf(text)).unwrap();
    }
    let view = view("hoa don", false);
    let start = Instant::now();
    let old = one_by_one(&lab.0, &view);
    let one = start.elapsed();
    assert_eq!((old.deep.len(), old.unopened), (30, 0));
    for readers in [2, 3] {
        let (found, times) = threaded(&lab.0, &view, pace(readers, 20_000));
        assert_eq!(found, old);
        println!(
            "ĐO | 60 PDF: lần lượt {one:?}, {readers} luồng {:?}",
            times.all
        );
    }
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn dung_ngay_va_khong_gui_tiep() {
    let lab = Lab::new("noi-dung-dung");
    let text = "phiếu nhập kho ".repeat(20_000);
    for number in 0..300 {
        lab.file(&format!(r"Kho\{number}.txt"), &text);
    }
    let view = view("hoa don", false);
    let full = threaded(&lab.0, &view, pace(2, 20_000)).1.all;
    for wait in [0, 20, 100, 300] {
        let stop = AtomicBool::new(false);
        let stopped = Mutex::new(None);
        let mut is_done = false;
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(wait));
                *stopped.lock().unwrap() = Some(Instant::now());
                stop.store(true, Ordering::Relaxed);
            });
            // `search` chỉ trả về khi mọi luồng đã dừng.
            search(
                &lab.0,
                &view,
                &HashSet::new(),
                &Kept::default(),
                &stop,
                &mut |part| {
                    is_done |= part.is_last;
                },
            );
        });
        // Máy rất nhanh có thể xong trước khi bị dừng.
        let Some(time) = *stopped.lock().unwrap() else {
            continue;
        };
        assert!(
            time.elapsed() < Duration::from_millis(500),
            "{wait}: {:?}",
            time.elapsed()
        );
        assert!(!is_done || full < Duration::from_millis(wait * 2 + 50));
    }
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn qua_nhieu_ket_qua_thi_cat() {
    let lab = Lab::new("noi-dung-nhieu");
    lab.folder("Kho");
    let count = LIMIT + 50;
    for number in 0..count {
        fs::write(lab.at(&format!(r"Kho\{number}.txt")), "hoa don").unwrap();
    }
    let (found, _) = threaded(&lab.0, &view("hoa don", false), pace(3, 100));
    assert!(found.is_cut);
    assert_eq!(found.deep.len(), LIMIT);
}

/// 1.500 Word và 1.500 file chữ, khoảng 64 KB chữ mỗi file.
#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn do_toc_do() {
    let lab = Lab::new("noi-dung-do");
    let words = "hóa đơn thanh toán tháng năm khách hàng công trình vật tư xi măng";
    let words: Vec<&str> = words.split(' ').collect();
    let mut state = 1u64;
    for number in 0..3000 {
        let mut text = String::new();
        while text.len() < 64 << 10 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            text += words[(state >> 40) as usize % words.len()];
            text += &format!(" {} ", (state >> 33) % 1000);
        }
        if number % 200 == 7 {
            text += "zebra77";
        }
        let place = format!(r"Kho\{}\{}", number % 5, number % 12);
        lab.folder(&place);
        if number % 2 == 0 {
            lab.file(&format!(r"{place}\ghi {number}.txt"), &text);
        } else {
            let text = format!("<w:t>{text}</w:t>");
            let path = lab.at(&format!(r"{place}\thu {number}.docx"));
            pack(&path, &[("word/document.xml", &text)]);
        }
    }
    lab.file(r"Kho\4\11\Zebra77 cuoi.txt", "ten");

    let view = view("zebra77", false);
    let old = one_by_one(&lab.0, &view); // Lượt đầu để làm nóng.
    let middle = |mut times: Vec<Duration>| {
        times.sort();
        times[times.len() / 2]
    };
    let mut one = Vec::new();
    for _ in 0..5 {
        let start = Instant::now();
        assert_eq!(one_by_one(&lab.0, &view), old);
        one.push(start.elapsed());
    }
    let one = middle(one);
    println!(
        "ĐO | tìm trong 3.000 file, máy {} nhân thật: lần lượt {one:?}",
        qcfile::win::cores()
    );
    for readers in [2, 3] {
        let (mut all, mut names) = (Vec::new(), Vec::new());
        for _ in 0..5 {
            let (found, times) = threaded(&lab.0, &view, pace(readers, 20_000));
            assert_eq!(found, old);
            all.push(times.all);
            names.push(times.names);
        }
        let (all, names) = (middle(all), middle(names));
        println!(
            "ĐO | {readers} luồng: {all:?}, nhanh hơn {:.2} lần, mục khớp tên sau {names:?}",
            one.as_secs_f64() / all.as_secs_f64()
        );
        assert!(names < Duration::from_millis(500), "{names:?}");
    }
}

/// RAM riêng của tiến trình này, tính bằng MB.
fn memory() -> usize {
    use windows::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    };
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: biến cục bộ, đúng cỡ.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) }.unwrap();
    counters.PagefileUsage >> 20
}

/// Ghi file và lùi giờ sửa, vì file vừa sửa thì chưa được nhớ.
fn old_file(lab: &Lab, name: &str, text: &str, minutes: u64) {
    let path = lab.file(name, text);
    let time = SystemTime::now() - Duration::from_secs(minutes * 60);
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

/// Gõ thêm và bớt chữ với 3.000 file đã nhớ: kết quả như đọc lại hết, mà không quá 100 ms.
#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn do_toc_do_go_tiep() {
    let lab = Lab::new("noi-dung-nho");
    for number in 0..3000 {
        let text = format!("phiếu nhập kho số {number} xi măng ").repeat(150);
        let extra = ["hóa đơn", "hóa chất", "hoa", ""][number % 4];
        let name = format!(r"Kho\{}\{}\ghi {number}.txt", number % 5, number % 12);
        old_file(&lab, &name, &(text + extra), 60);
    }
    let before = memory();
    let kept = Kept::default();
    let first = again(&lab.0, &view("hoa", false), pace(2, 20_000), &kept).1;
    println!(
        "ĐO | tìm lần đầu 3.000 file nhỏ {:?}, giữ {} MB chữ",
        first.all,
        kept.bytes() >> 20
    );
    for query in [
        "hoa d",
        "hoa don",
        "hoa",
        "hóa c",
        "kho so 77",
        "kh",
        "khong co",
    ] {
        let view = view(query, false);
        let (found, times) = again(&lab.0, &view, pace(2, 20_000), &kept);
        assert_eq!(found, one_by_one(&lab.0, &view), "{query}");
        println!("ĐO | gõ tiếp “{query}”: {:?}", times.all);
        assert!(times.all < Duration::from_millis(100), "{:?}", times.all);
    }

    // Sửa nội dung, cỡ giữ nguyên: phải thấy chữ mới, không còn thấy chữ cũ.
    lab.file(r"Kho\sua.txt", "x");
    old_file(&lab, r"Kho\sua.txt", "zebra", 50);
    let count = |query: &str| {
        let view = view(query, false);
        again(&lab.0, &view, pace(2, 20_000), &kept).0.deep.len()
    };
    assert_eq!((count("zebra"), count("camel")), (1, 0));
    old_file(&lab, r"Kho\sua.txt", "camel", 40);
    assert_eq!((count("zebra"), count("camel")), (0, 1));
    fs::write(lab.at(r"Kho\sua.txt"), "tiger").unwrap();
    assert_eq!((count("camel"), count("tiger")), (0, 1));
    fs::write(lab.at(r"Kho\sua.txt"), "zebra").unwrap();
    assert_eq!((count("tiger"), count("zebra")), (0, 1));

    let during = memory();
    drop(kept);
    let after = memory();
    println!("ĐO | RAM: trước {before} MB, đang nhớ {during} MB, bỏ rồi {after} MB");
    assert!(after <= before + 8, "{before} {during} {after}");
}
