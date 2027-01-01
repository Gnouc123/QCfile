//! Tìm nhanh qua QCsearch, với một pipe giả trả lời thay cho nó (PLAN.md, B11). Kết quả cuối phải giống
//! hệt khi đi từng thư mục. Chỉ chạy trên máy ảo của GitHub.
#![cfg(windows)]

mod chung;

use std::{
    collections::HashSet,
    ffi::OsString,
    fs::{self, File},
    io::{Read, Write},
    os::windows::{ffi::OsStrExt, io::FromRawHandle},
    path::Path,
    process::Command,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use chung::Lab;
use qcfile::{
    ask::pipe::{Reply, ask},
    list::search::{Part, Quick, quick, search},
    model::{
        entry::Sort,
        text::{fold, matches},
        view::{Days, Find, View},
    },
};
use windows::{
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::PIPE_ACCESS_DUPLEX,
        System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_TYPE_BYTE},
    },
    core::HSTRING,
};

/// Cách pipe giả trả lời.
#[derive(Clone, Default)]
struct Fake {
    paths: Vec<Vec<u8>>,
    /// `None` là đúng bằng số đường dẫn.
    total: Option<u64>,
    excluded: Vec<String>,
    /// 1 là ổ sẵn sàng.
    state: u8,
    silent: bool,
    reversed: bool,
    /// Chỉ gửi ngần này byte rồi đóng.
    cut: Option<usize>,
    bad_query: bool,
}

fn text(bytes: &[u8]) -> Vec<u8> {
    [&(bytes.len() as u32).to_le_bytes(), bytes].concat()
}

fn packet(kind: u8, id: [u8; 4], content: &[u8]) -> Vec<u8> {
    text(&[&[1, kind], &id[..], content].concat())
}

impl Fake {
    fn answer(&self, kind: u8, id: [u8; 4], letter: u8) -> Vec<u8> {
        match kind {
            1 if self.bad_query => packet(2, id, &text(b"x")),
            1 => {
                let total = self.total.unwrap_or(self.paths.len() as u64);
                let mut body = [&total.to_le_bytes()[..], &[0]].concat();
                for path in &self.paths {
                    // Cỡ và ngày sai: app phải tự hỏi Windows.
                    body.extend([0; 13]);
                    body.extend(text(path));
                }
                body.push(0xFF);
                packet(1, id, &body)
            }
            2 => packet(3, id, &[1, letter, self.state, 5, 0, 0, 0, 0, 0, 0, 0]),
            5 => {
                let mut body = vec![0, self.excluded.len() as u8];
                for path in &self.excluded {
                    body.extend(text(path.as_bytes()));
                }
                body.extend(text(b""));
                packet(5, id, &body)
            }
            _ => panic!("gói loại {kind}"),
        }
    }

    /// Mở pipe và trả lời một lượt nối. Trả về tên pipe, và câu tìm đã nhận.
    fn start(self, letter: u8) -> (String, mpsc::Receiver<String>) {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!(r"\\.\pipe\QCfile-thu-{}-{number}", std::process::id());
        // SAFETY: chuỗi sống tới hết câu lệnh; handle giao cho `File` giữ.
        let mut pipe = unsafe {
            let pipe = CreateNamedPipeW(
                &HSTRING::from(&*name),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE,
                1,
                1 << 16,
                1 << 16,
                0,
                None,
            );
            assert!(!pipe.is_invalid());
            File::from_raw_handle(pipe.0)
        };
        let (sender, asked) = mpsc::channel();
        thread::spawn(move || {
            use std::os::windows::io::AsRawHandle;
            // SAFETY: handle còn mở. Bên kia nối trước thì hàm báo lỗi, vẫn dùng được.
            let _ = unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None) };
            let mut answers = Vec::new();
            for _ in 0..3 {
                let mut head = [0; 4];
                if pipe.read_exact(&mut head).is_err() {
                    return;
                }
                let mut body = vec![0; u32::from_le_bytes(head) as usize];
                pipe.read_exact(&mut body).unwrap();
                assert_eq!(body[0], 1, "phiên bản");
                if body[1] == 1 {
                    let _ = sender.send(String::from_utf8(body[16..].to_vec()).unwrap());
                }
                if body[1] == 5 {
                    assert_eq!(
                        body[6..],
                        [0],
                        "chỉ được hỏi, không được sửa cài đặt QCsearch"
                    );
                }
                answers.push(self.answer(body[1], body[2..6].try_into().unwrap(), letter));
            }
            if self.silent {
                let _ = pipe.read(&mut [0]); // Tới khi bên kia bỏ đi.
                return;
            }
            if self.reversed {
                answers.reverse();
            }
            let all = answers.concat();
            let _ = pipe.write_all(&all[..self.cut.unwrap_or(all.len())]);
            if self.cut.is_none() {
                let _ = pipe.read(&mut [0]);
            }
        });
        (name, asked)
    }
}

fn timed_ask(name: &str) -> (Option<Reply>, Duration) {
    let start = Instant::now();
    let until = start + Duration::from_millis(500);
    let reply = ask(name, "\"a\"", &AtomicBool::new(false), until);
    (reply, start.elapsed())
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn hoi_qua_pipe() {
    let good = Fake {
        paths: vec![br"D:\Kho\a".to_vec()],
        excluded: vec![r"D:\Tam".into()],
        state: 1,
        ..Fake::default()
    };
    for reversed in [false, true] {
        let fake = Fake {
            reversed,
            ..good.clone()
        };
        let (reply, _) = timed_ask(&fake.start(b'd').0);
        let reply = reply.unwrap();
        assert_eq!((reply.total, reply.hits.len()), (1, 1));
        assert_eq!(reply.hits[0].path, br"D:\Kho\a");
        assert_eq!(
            (reply.ready, reply.excluded),
            (vec!['D'], vec![r"D:\Tam".to_owned()])
        );
    }

    let silent = Fake {
        silent: true,
        ..good.clone()
    };
    let (reply, time) = timed_ask(&silent.start(b'D').0);
    assert!(
        reply.is_none() && time < Duration::from_millis(600),
        "{time:?}"
    );
    println!("ĐO | pipe im lặng: thôi sau {time:?}");

    for cut in [0, 3, 20, 60] {
        let fake = Fake {
            cut: Some(cut),
            ..good.clone()
        };
        let (reply, time) = timed_ask(&fake.start(b'D').0);
        assert!(
            reply.is_none() && time < Duration::from_millis(400),
            "{cut}: {time:?}"
        );
    }
    let bad_query = Fake {
        bad_query: true,
        ..good.clone()
    };
    assert!(timed_ask(&bad_query.start(b'D').0).0.is_none());

    let (reply, time) = timed_ask(r"\\.\pipe\QCfile-khong-co");
    assert!(
        reply.is_none() && time < Duration::from_millis(20),
        "{time:?}"
    );
    println!("ĐO | không có pipe: thôi sau {time:?}");
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn dung_giua_chung_va_khong_mo_file() {
    let silent = Fake {
        silent: true,
        ..Fake::default()
    };
    let (name, _asked) = silent.start(b'D');
    let stop = AtomicBool::new(false);
    let start = Instant::now();
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(100));
            stop.store(true, Ordering::Relaxed);
        });
        assert!(ask(&name, "a", &stop, start + Duration::from_secs(5)).is_none());
    });
    assert!(
        start.elapsed() < Duration::from_millis(400),
        "{:?}",
        start.elapsed()
    );

    let lab = Lab::new("khong-phai-pipe");
    let file = lab.file("a.txt", "giu nguyen");
    assert!(timed_ask(file.to_str().unwrap()).0.is_none());
    assert_eq!(chung::read(&file).as_deref(), Some("giu nguyen"));
}

fn view(filter: &str, show_hidden: bool) -> View {
    View {
        filter: filter.into(),
        find: Find::default(),
        show_hidden,
        sort: Sort::default(),
        group: None,
        days: Days::default(),
        is_flat: false,
    }
}

/// Tên, thuộc tính, cỡ, ngày tạo, ngày sửa.
type Row = (OsString, u32, u64, u64, u64);

fn add(rows: &mut Vec<Row>, part: Part) {
    rows.extend(part.entries.into_iter().map(|entry| {
        (
            entry.name,
            entry.attributes,
            entry.size,
            entry.created,
            entry.modified,
        )
    }));
}

fn walked(folder: &Path, view: &View, skip: &HashSet<OsString>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut is_done = false;
    search(
        folder,
        view,
        skip,
        &qcfile::model::kept::Kept::default(),
        &AtomicBool::new(false),
        &mut |part| {
            is_done |= part.is_last;
            add(&mut rows, part);
        },
    );
    assert!(is_done);
    rows
}

/// Mọi đường dẫn mà QCsearch thật sẽ trả lời: khớp tên, không để ý file ẩn.
fn indexed(folder: &Path, words: &str, found: &mut Vec<Vec<u8>>) {
    for entry in fs::read_dir(folder).unwrap().map(Result::unwrap) {
        let name = entry.file_name();
        if matches(&fold(&name.to_string_lossy()), words) {
            found.push(entry.path().to_str().unwrap().into());
        }
        if entry.file_type().unwrap().is_dir() {
            indexed(&entry.path(), words, found);
        }
    }
}

/// Tìm hai cách rồi so. Trả về việc QCsearch có trả lời đủ không, và số mục.
fn compare(folder: &Path, view: &View, fake: Fake) -> (bool, usize) {
    let letter = folder.to_str().unwrap().as_bytes()[0];
    let (name, asked) = fake.start(letter);
    let mut rows = Vec::new();
    let mut last = 0;
    let result = quick(folder, view, &name, &AtomicBool::new(false), &mut |part| {
        assert!(part.is_indexed);
        last += usize::from(part.is_last);
        add(&mut rows, part);
    });
    let query = asked.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(
        query.ends_with(&format!(" path:\"{}\"", folder.display())),
        "{query}"
    );
    let is_whole = result == Quick::Whole;
    assert_eq!(last, usize::from(is_whole), "chỉ báo xong khi đã đủ");
    match result {
        Quick::Whole => {}
        Quick::Some(skip) => {
            assert_eq!(skip.len(), rows.len());
            rows.extend(walked(folder, view, &skip));
        }
        Quick::No => {
            assert!(rows.is_empty());
            rows = walked(folder, view, &HashSet::new());
        }
    }
    let mut old = walked(folder, view, &HashSet::new());
    old.sort();
    rows.sort();
    assert_eq!(rows, old);
    (is_whole, rows.len())
}

fn run(command: &mut Command) {
    assert!(command.output().unwrap().status.success());
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn ket_qua_giong_het_cach_cu() {
    let lab = Lab::new("tim-nhanh");
    let folder = lab.folder("Kho");
    lab.file(r"Kho\Hóa đơn ngoài cùng.txt", "0");
    lab.file(r"Kho\Một\Hóa đơn 1.txt", "12345");
    lab.file(r"Kho\Một\Hai\HOA DON 2.txt", "2");
    lab.file(r"Kho\Một\Hai\khac.txt", "x");
    lab.folder(r"Kho\Một\Hóa đơn cũ");
    lab.file(r"Kho\An\Trong\hoa don an.txt", "an");
    lab.file(r"Kho\Một\hoa don an.txt", "an");
    lab.file(r"Khổ\Con\hoa don 9.txt", "9");
    lab.file(r"Kho 2\Con\hoa don 8.txt", "8");
    run(Command::new("attrib").arg("+h").arg(lab.at(r"Kho\An")));
    run(Command::new("attrib")
        .arg("+h")
        .arg(lab.at(r"Kho\Một\hoa don an.txt")));
    // Junction tới một thư mục ở ngoài; QCsearch giả vẫn nêu file phía sau nó.
    lab.file(r"Ngoai\hoa don sau junction.txt", "7");
    let link = lab.at(r"Kho\Một\Noi");
    run(Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(lab.at("Ngoai")));

    let mut paths = Vec::new();
    indexed(&lab.0, "hoa don", &mut paths);
    paths.push(
        link.join("hoa don sau junction.txt")
            .to_str()
            .unwrap()
            .into(),
    );
    paths.push(
        folder
            .join(r"Một\hoa don da xoa.txt")
            .to_str()
            .unwrap()
            .into(),
    );
    let fake = Fake {
        paths,
        state: 1,
        ..Fake::default()
    };

    let plain = view("hóa ĐƠN", false);
    let all = view("hóa ĐƠN", true);
    assert_eq!(compare(&folder, &plain, fake.clone()), (true, 3));
    assert_eq!(compare(&folder, &all, fake.clone()), (true, 5));

    // Chưa đủ thì phần còn lại do cách cũ tìm.
    let few = Fake {
        paths: fake.paths[..fake.paths.len() / 2].to_vec(),
        total: Some(5000),
        ..fake.clone()
    };
    assert_eq!(compare(&folder, &all, few), (false, 5));
    let inner = folder.join(r"Một\Hai").to_str().unwrap().to_owned();
    let excluded = Fake {
        paths: fake
            .paths
            .iter()
            .filter(|path| !path.starts_with(inner.as_bytes()))
            .cloned()
            .collect(),
        excluded: vec![inner],
        ..fake.clone()
    };
    assert_eq!(compare(&folder, &all, excluded), (false, 5));
    // Đường dẫn lạ: không lấy, và không coi là đủ.
    for odd in [
        br"\..\..\Ngoai\a".to_vec(),
        br"\*\*".to_vec(),
        b"\\a\\\xFF".to_vec(),
    ] {
        let mut bad = fake.clone();
        bad.paths
            .push([folder.to_str().unwrap().as_bytes(), &odd].concat());
        assert_eq!(compare(&folder, &plain, bad), (false, 3));
    }
    for state in [0, 2, 3, 4] {
        assert_eq!(
            compare(
                &folder,
                &plain,
                Fake {
                    state,
                    ..fake.clone()
                }
            ),
            (false, 3)
        );
    }
    assert_eq!(
        compare(
            &folder,
            &plain,
            Fake {
                bad_query: true,
                ..fake
            }
        ),
        (false, 3)
    );
}

#[test]
#[ignore = "chỉ chạy trên máy ảo"]
fn ten_co_ky_tu_le_van_dung_file() {
    let lab = Lab::new("ky-tu-le");
    let folder = lab.folder("Kho");
    lab.folder(r"Kho\Con");
    // Một nửa ký tự lẻ trong tên: đổi sai là trúng nhầm file khác.
    let mut name = OsString::from("phieu");
    name.push(<OsString as std::os::windows::ffi::OsStringExt>::from_wide(
        &[0xD800],
    ));
    fs::write(folder.join("Con").join(&name), "le").unwrap();
    fs::write(folder.join("Con").join("phieu\u{FFFD}"), "khac file").unwrap();
    let start = folder
        .join("Con")
        .join("phieu")
        .to_str()
        .unwrap()
        .as_bytes()
        .to_vec();
    let paths = vec![
        [&start[..], b"\xED\xA0\x80"].concat(),
        [&start[..], "\u{FFFD}".as_bytes()].concat(),
    ];
    let fake = Fake {
        paths,
        state: 1,
        ..Fake::default()
    };
    assert_eq!(compare(&folder, &view("phieu", false), fake), (true, 2));
    let rows = walked(&folder, &view("phieu", false), &HashSet::new());
    assert!(
        rows.iter()
            .any(|row| row.0.encode_wide().last() == Some(0xD800))
    );
}
