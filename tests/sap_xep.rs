//! Sắp xếp và chia nhóm phải ra đúng thứ tự của bản 1.11.0, mọi cột, tăng và giảm.

use std::{cmp::Ordering, sync::Arc, time::Instant};

use qcfile::model::{
    entry::{Column, DIRECTORY, Entry, HIDDEN, More, Sort},
    text::{fold, matches, natural},
    view::{DAY, Days, Find, HEADING, View, arrange},
};

/// Cách của bản 1.11.0, chép nguyên: tính lại chuỗi ở mỗi lần so.
mod old {
    use super::*;

    pub fn arrange(entries: &[Entry], view: &View) -> (Vec<u32>, Vec<String>) {
        let query = fold(&view.filter);
        let mut rows: Vec<u32> = (0..entries.len() as u32)
            .filter(|row| {
                let entry = &entries[*row as usize];
                entry.is_shown(view.show_hidden)
                    && (matches(&entry.key, &query) || (view.find.content && entry.has_text))
                    && view.find.fits(entry, &view.days)
            })
            .collect();
        let Some(column) = view.group else {
            rows.sort_by(|a, b| compare(&entries[*a as usize], &entries[*b as usize], view.sort));
            return (rows, Vec::new());
        };
        let mut grouped: Vec<((u8, String), u32)> = rows
            .into_iter()
            .map(|row| (group_of(&entries[row as usize], column, &view.days), row))
            .collect();
        let turn = view.sort.column == column && view.sort.descending;
        grouped.sort_by(|(one, a), (two, b)| {
            // Nhóm "không có" luôn ở cuối.
            let order = match (one.0 == LAST, two.0 == LAST) {
                (false, false) if turn => order_of(two, one),
                _ => order_of(one, two),
            };
            order.then_with(|| compare(&entries[*a as usize], &entries[*b as usize], view.sort))
        });
        let (mut out, mut headings) = (Vec::with_capacity(grouped.len()), Vec::new());
        for ((_, label), row) in grouped {
            if headings.last() != Some(&label) {
                out.push(HEADING | headings.len() as u32);
                headings.push(label);
            }
            out.push(row);
        }
        (out, headings)
    }

    fn order_of(a: &(u8, String), b: &(u8, String)) -> Ordering {
        a.0.cmp(&b.0)
            .then_with(|| natural(&fold(&a.1), &fold(&b.1)))
            .then_with(|| a.1.cmp(&b.1))
    }

    fn compare(a: &Entry, b: &Entry, sort: Sort) -> Ordering {
        let by_name =
            |a: &Entry, b: &Entry| natural(&a.key, &b.key).then_with(|| a.name.cmp(&b.name));
        let more = |entry: &Entry| entry.more.clone().unwrap_or_default();
        let order = match sort.column {
            Column::Name => by_name(a, b),
            Column::Modified => a.modified.cmp(&b.modified),
            Column::Created => a.created.cmp(&b.created),
            Column::Kind => a.extension().cmp(&b.extension()),
            Column::Size => a.size.cmp(&b.size),
            Column::Place => natural(&fold(&a.place()), &fold(&b.place())),
            Column::Author => natural(&fold(&more(a).author), &fold(&more(b).author)),
            Column::Pixels => more(a).area().cmp(&more(b).area()),
            Column::Length => more(a).length.cmp(&more(b).length),
            Column::Free => more(a).free.cmp(&more(b).free),
        };
        let order = if sort.descending {
            order.reverse()
        } else {
            order
        };
        // Bằng nhau thì theo tên từ A tới Z, dù đang sắp giảm dần.
        let order = order.then_with(|| by_name(a, b));
        b.is_dir().cmp(&a.is_dir()).then(order)
    }

    const LAST: u8 = u8::MAX;

    /// Nhóm của một mục: thứ tự của nhóm và tên nhóm.
    fn group_of(entry: &Entry, column: Column, days: &Days) -> (u8, String) {
        let folder = || (0, "Thư mục".to_owned());
        let (order, label) = match column {
            Column::Modified => day_group(entry.modified, days),
            Column::Created => day_group(entry.created, days),
            Column::Size if entry.is_dir() => return folder(),
            Column::Size => match entry.size {
                ..0x10_0000 => (1, "Dưới 1 MB"),
                0x10_0000..0x640_0000 => (2, "Từ 1 tới 100 MB"),
                0x640_0000..0x4000_0000 => (3, "Từ 100 MB tới 1 GB"),
                _ => (4, "Trên 1 GB"),
            },
            Column::Kind if entry.is_dir() => return folder(),
            Column::Kind => return (1, entry.kind()),
            Column::Author | Column::Length | Column::Pixels if entry.is_dir() => return folder(),
            Column::Author => {
                let author = entry.more.as_ref().map(|more| more.author.clone());
                match author.filter(|author| !author.is_empty()) {
                    Some(author) => return (1, author),
                    None => (LAST, "Không có tác giả"),
                }
            }
            _ => {
                let first = entry.key.trim_start().chars().next().unwrap_or(' ');
                return match first {
                    '0'..='9' => (0, "0 – 9".into()),
                    _ if first.is_alphabetic() => (1, first.to_uppercase().collect()),
                    _ => (LAST, "Ký tự khác".into()),
                };
            }
        };
        (order, label.to_owned())
    }

    fn day_group(time: u64, days: &Days) -> (u8, &'static str) {
        match time {
            0 => (LAST, "Không rõ ngày"),
            _ if time >= days.today => (9, "Hôm nay"),
            _ if time >= days.yesterday => (8, "Hôm qua"),
            _ if time >= days.week => (7, "Đầu tuần này"),
            _ if time >= days.last_week => (6, "Tuần trước"),
            _ if time >= days.month => (5, "Đầu tháng này"),
            _ if time >= days.last_month => (4, "Tháng trước"),
            _ if time >= days.year => (3, "Đầu năm nay"),
            _ if time >= days.last_year => (2, "Năm trước"),
            _ => (1, "Lâu hơn nữa"),
        }
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % limit
    }
    fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(list.len() as u64) as usize]
    }
}

/// Nhiều giá trị trùng nhau, hoặc khác nhau mà so thì bằng (`7` và `07`, có dấu và không dấu).
fn made(count: usize, random: &mut Random) -> Vec<Entry> {
    let extensions = [".pdf", ".docx", ".TXT", ".txt", ".jpg", "", ".Đuôi"];
    let authors = ["", "An", "an", "Ân", "Bình 2", "Bình 10", "Bình 02"];
    (0..count)
        .map(|_| {
            let name = format!(
                "{} {}{}",
                random.pick(&["Hóa đơn", "Hoa don", "phiếu", "_x", "9"]),
                random.pick(&["1", "01", "2", "10", "a"]),
                random.pick(&extensions),
            );
            let attributes = random.pick(&[0, 0, 0, 0, DIRECTORY, HIDDEN]);
            let size = random.pick(&[0, 5, 2 << 20, 200 << 20, 2 << 30]);
            let days = [0, 100, 500, 900, 960, 990, 995, 998, 999, 1000];
            let (one, two) = (random.pick(&days) * DAY, random.pick(&days) * DAY);
            let mut entry = Entry::new(name.into(), attributes, size, one, two);
            if random.below(3) > 0 {
                let place = format!(
                    "{}\\{}",
                    random.pick(&["Năm 2026", "nam 2026", "Năm 7", "Năm 07"]),
                    random.pick(&["Tháng 1", "Tháng 01", "Tháng 12", "khác"]),
                );
                entry = entry.within(place.as_ref());
            }
            if random.below(2) > 0 {
                entry.more = Some(Arc::new(More {
                    author: random.pick(&authors).into(),
                    pixels: (random.below(3) as u32, 7),
                    length: random.below(3),
                    free: [None, Some(1), Some(2)][random.below(3) as usize],
                    ..More::default()
                }));
            }
            entry
        })
        .collect()
}

fn days() -> Days {
    Days {
        today: 1000 * DAY,
        yesterday: 999 * DAY,
        week: 998 * DAY,
        last_week: 991 * DAY,
        month: 985 * DAY,
        last_month: 955 * DAY,
        year: 800 * DAY,
        last_year: 435 * DAY,
    }
}

#[test]
fn thu_tu_nhu_cu() {
    let mut random = Random(1);
    for round in 0..12 {
        let entries = made(round * 20, &mut random);
        for filter in ["", "hoa"] {
            for group in Column::GROUPS.into_iter().map(Some).chain([None]) {
                for column in Column::ALL {
                    for descending in [false, true] {
                        let view = View {
                            filter: filter.into(),
                            find: Find::default(),
                            sort: Sort { column, descending },
                            group,
                            days: days(),
                            ..View::default()
                        };
                        assert_eq!(
                            arrange(&entries, &view),
                            old::arrange(&entries, &view),
                            "{column:?} {descending} {group:?}"
                        );
                    }
                }
            }
        }
    }
}

/// Chạy bằng bản release: `cargo test --release --test sap_xep -- --ignored --nocapture`.
#[test]
#[ignore = "đo tốc độ"]
fn do_sap_xep() {
    let mut random = Random(1);
    let entries: Vec<Entry> = (0..20_000)
        .map(|number| {
            let extension = random.pick(&["pdf", "docx", "xlsx", "jpg", "TXT", "zip"]);
            let name = format!("Hóa đơn {}-{number}.{extension}", random.below(90_000));
            let attributes = random.pick(&[0, 0, 0, 0, 0, DIRECTORY]);
            let (size, time) = (random.below(1 << 31), random.below(1000) * DAY);
            let place = format!("Năm {}\\Tháng {}", random.below(26), random.below(12));
            let mut entry =
                Entry::new(name.into(), attributes, size, time, time).within(place.as_ref());
            entry.more = Some(Arc::new(More {
                author: format!("Người viết {}", random.below(50)),
                length: random.below(1000),
                ..More::default()
            }));
            entry
        })
        .collect();
    let time = |run: &dyn Fn()| {
        let mut times: Vec<f64> = (0..5)
            .map(|_| {
                let start = Instant::now();
                run();
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[2]
    };
    let mut slow = Vec::new();
    for group in [None, Some(Column::Kind), Some(Column::Author)] {
        for column in Column::ALL {
            let view = View {
                sort: Sort {
                    column,
                    descending: false,
                },
                group,
                days: days(),
                ..View::default()
            };
            let before = time(&|| drop(std::hint::black_box(old::arrange(&entries, &view))));
            let after = time(&|| drop(std::hint::black_box(arrange(&entries, &view))));
            println!(
                "ĐO | sắp 20.000 mục, {column:?}, nhóm {group:?}: {before:.0} ms còn {after:.0} ms"
            );
            if after > 50.0 {
                slow.push((column, group, after));
            }
        }
    }
    assert!(slow.is_empty(), "quá 50 ms: {slow:?}");
}
