//! Ghép và tách các gói tin trao đổi với dịch vụ QCsearch. Số ghi theo thứ tự byte thấp trước.

/// Dịch vụ không trả nhiều kết quả hơn số này.
pub const MOST: u16 = 200;
/// Câu tìm dài nhất dịch vụ nhận, tính bằng byte.
pub const LONGEST: usize = 4096;
const VERSION: u8 = 1;
const BIGGEST: usize = 1 << 20;

pub enum Ask<'a> {
    Search {
        limit: u16,
        utc_offset: i32,
        text: &'a str,
    },
    /// Trạng thái từng ổ đĩa.
    Status,
    /// Các ổ và thư mục QCsearch không xem.
    Scope,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// WTF-8: UTF-8 cộng thêm các nửa ký tự lẻ mà tên file Windows cho phép.
    pub path: Vec<u8>,
    pub is_dir: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Files {
        total: u64,
        hits: Vec<Hit>,
    },
    BadQuery,
    /// Chữ ổ đĩa và trạng thái; 1 là sẵn sàng.
    Drives(Vec<(char, u8)>),
    Scope {
        excluded: Vec<String>,
    },
}

/// Cả gói, gồm 4 byte độ dài ở đầu.
pub fn encode(id: u32, ask: &Ask) -> Vec<u8> {
    let mut body = vec![VERSION];
    let kind = match ask {
        Ask::Search { .. } => 1,
        Ask::Status => 2,
        Ask::Scope => 5,
    };
    body.push(kind);
    body.extend(id.to_le_bytes());
    match ask {
        Ask::Search {
            limit,
            utc_offset,
            text,
        } => {
            body.extend(limit.to_le_bytes());
            body.extend(utc_offset.to_le_bytes());
            body.extend((text.len() as u32).to_le_bytes());
            body.extend(text.as_bytes());
        }
        Ask::Status => {}
        // Chỉ hỏi. Byte 1 ở đây là lệnh thay cài đặt QCsearch của cả máy: không bao giờ gửi.
        Ask::Scope => body.push(0),
    }
    let mut packet = (body.len() as u32).to_le_bytes().to_vec();
    packet.extend(body);
    packet
}

/// Độ dài phần sau 4 byte đầu.
pub fn body_len(head: [u8; 4]) -> Option<usize> {
    let length = u32::from_le_bytes(head) as usize;
    (1..=BIGGEST).contains(&length).then_some(length)
}

/// Phần chưa đọc của gói. Thiếu byte thì mọi hàm trả `None`.
struct Rest<'a>(&'a [u8]);

impl<'a> Rest<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|bytes| bytes[0])
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let length = self.u32()?;
        self.take(length as usize)
    }
}

/// `body` không gồm 4 byte độ dài. Trả về số thứ tự của câu hỏi và câu trả lời.
pub fn decode(body: &[u8]) -> Option<(u32, Answer)> {
    let mut rest = Rest(body);
    if rest.u8()? != VERSION {
        return None;
    }
    let kind = rest.u8()?;
    let id = rest.u32()?;
    let answer = match kind {
        1 => {
            let total = rest.u64()?;
            rest.u8()?; // Có ổ nào đó đang cập nhật, không rõ ổ nào.
            let mut hits = Vec::new();
            loop {
                let is_dir = match rest.u8()? {
                    0 => false,
                    1 => true,
                    0xFF => break,
                    _ => return None,
                };
                rest.u64()?;
                rest.u32()?;
                let path = rest.bytes()?.to_vec();
                hits.push(Hit { path, is_dir });
            }
            Answer::Files { total, hits }
        }
        2 => {
            rest.bytes()?;
            Answer::BadQuery
        }
        3 => {
            let mut drives = Vec::new();
            for _ in 0..rest.u8()? {
                let letter = char::from(rest.u8()?).to_ascii_uppercase();
                drives.push((letter, rest.u8()?));
                rest.u32()?;
                rest.bytes()?;
            }
            Answer::Drives(drives)
        }
        5 => {
            let off = rest.u8()?;
            rest.take(usize::from(off))?;
            let mut excluded = Vec::new();
            for _ in 0..rest.u8()? {
                excluded.push(String::from_utf8(rest.bytes()?.to_vec()).ok()?);
            }
            // Dịch vụ báo lỗi thì danh sách trên có thể thiếu: không dựa vào được.
            if !rest.bytes()?.is_empty() {
                return None;
            }
            Answer::Scope { excluded }
        }
        _ => return None,
    };
    rest.0.is_empty().then_some((id, answer))
}

/// Câu tìm: các từ đã `fold`, chỉ trong `folder`. Trong ngoặc kép thì `|`, `!`, `*`, `:` là chữ thường.
pub fn query(folded: &str, folder: &str) -> String {
    let mut text = String::new();
    for word in folded.split_whitespace() {
        text += &format!("\"{word}\" ");
    }
    text + &format!("path:\"{folder}\"")
}

/// WTF-8 sang UTF-16, giữ nguyên nửa ký tự lẻ để không trúng nhầm file. Byte hỏng là `None`.
pub fn wide(path: &[u8]) -> Option<Vec<u16>> {
    let mut units: Vec<u16> = Vec::with_capacity(path.len());
    let mut rest = path;
    let mut after_high = false;
    while !rest.is_empty() {
        let good = match std::str::from_utf8(rest) {
            Ok(text) => text,
            Err(error) => std::str::from_utf8(&rest[..error.valid_up_to()]).ok()?,
        };
        if good.contains('\0') {
            return None;
        }
        units.extend(good.encode_utf16());
        rest = &rest[good.len()..];
        if rest.is_empty() {
            break;
        }
        let (&[0xED, second @ 0xA0..=0xBF, third @ 0x80..=0xBF], after) =
            rest.split_first_chunk::<3>()?
        else {
            return None;
        };
        let unit = 0xD000 | u16::from(second & 0x3F) << 6 | u16::from(third & 0x3F);
        let is_low = unit >= 0xDC00;
        // Đủ hai nửa thì phải viết thành một ký tự 4 byte.
        if is_low && after_high && good.is_empty() {
            return None;
        }
        after_high = !is_low;
        units.push(unit);
        rest = after;
    }
    Some(units)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH: &str = "29 00 00 00 01 01 07 00 00 00 C8 00 70 62 00 00 19 00 00 00 22 68 6F 61 22 20 22 64 6F 6E 22 20 70 61 74 68 3A 22 44 3A 5C 4B 68 6F 22";
    const FILES: &str = "36 00 00 00 01 01 07 00 00 00 01 00 00 00 00 00 00 00 00 00 D2 04 00 00 00 00 00 00 E0 B3 4D 69 15 00 00 00 44 3A 5C 4B 68 6F 5C 48 C3 B3 61 20 C4 91 C6 A1 6E 2E 70 64 66 FF";
    const DRIVES: &str = "11 00 00 00 01 03 08 00 00 00 01 44 01 05 00 00 00 00 00 00 00";
    const SCOPE: &str =
        "17 00 00 00 01 05 09 00 00 00 01 45 01 06 00 00 00 44 3A 5C 54 61 6D 00 00 00 00";
    const BAD: &str = "0B 00 00 00 01 02 07 00 00 00 01 00 00 00 78";

    fn bytes(text: &str) -> Vec<u8> {
        text.split(' ')
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }
    /// Phần sau 4 byte độ dài, sau khi đã so độ dài.
    fn body(text: &str) -> Vec<u8> {
        let packet = bytes(text);
        let (head, body) = packet.split_first_chunk::<4>().unwrap();
        assert_eq!(body_len(*head), Some(body.len()));
        body.to_vec()
    }

    #[test]
    fn goi_mau() {
        let search = Ask::Search {
            limit: 200,
            utc_offset: 7 * 3600,
            text: r#""hoa" "don" path:"D:\Kho""#,
        };
        assert_eq!(encode(7, &search), bytes(SEARCH));
        assert_eq!(
            encode(8, &Ask::Status),
            bytes("06 00 00 00 01 02 08 00 00 00")
        );
        assert_eq!(
            encode(9, &Ask::Scope),
            bytes("07 00 00 00 01 05 09 00 00 00 00")
        );

        let hit = Hit {
            path: r"D:\Kho\Hóa đơn.pdf".into(),
            is_dir: false,
        };
        let files = Answer::Files {
            total: 1,
            hits: vec![hit],
        };
        assert_eq!(decode(&body(FILES)), Some((7, files)));
        assert_eq!(
            decode(&body(DRIVES)),
            Some((8, Answer::Drives(vec![('D', 1)])))
        );
        let scope = Answer::Scope {
            excluded: vec![r"D:\Tam".into()],
        };
        assert_eq!(decode(&body(SCOPE)), Some((9, scope)));
        assert_eq!(decode(&body(BAD)), Some((7, Answer::BadQuery)));
    }

    #[test]
    fn goi_hong() {
        for text in [FILES, DRIVES, SCOPE, BAD] {
            let good = body(text);
            for end in 0..good.len() {
                assert_eq!(decode(&good[..end]), None, "cắt còn {end} byte: {text}");
            }
            let mut long = good.clone();
            long.push(0);
            assert_eq!(decode(&long), None, "thừa một byte: {text}");
            let mut newer = good.clone();
            newer[0] = 2;
            assert_eq!(decode(&newer), None, "phiên bản 2: {text}");
        }
        // Số lượng và độ dài giả, lớn hơn phần còn lại.
        for (text, at) in [(FILES, 28), (DRIVES, 6), (SCOPE, 6), (SCOPE, 8), (BAD, 6)] {
            let mut fake = body(text);
            fake[at] = 0xFE;
            assert_eq!(decode(&fake), None, "byte {at}: {text}");
            if fake.len() >= at + 4 {
                fake[at..at + 4].fill(0xFF);
                assert_eq!(decode(&fake), None, "4 byte từ {at}: {text}");
            }
        }
        assert_eq!(body_len(0u32.to_le_bytes()), None);
        assert_eq!(body_len(1_048_576u32.to_le_bytes()), Some(1_048_576));
        assert_eq!(body_len(1_048_577u32.to_le_bytes()), None);
    }

    #[test]
    fn ky_tu_la() {
        let drive = [u16::from(b'D'), u16::from(b':'), u16::from(b'\\')];
        let lone = [&br"D:\"[..], b"\xED\xA0\x80"].concat();
        assert_eq!(wide(&lone), Some([&drive[..], &[0xD800]].concat()));
        let text = r"D:\Hóa đơn 😀.pdf";
        assert_eq!(wide(text.as_bytes()), Some(text.encode_utf16().collect()));
        let low_first = b"\xED\xB0\x80a\xED\xA0\x80";
        assert_eq!(wide(low_first), Some(vec![0xDC00, u16::from(b'a'), 0xD800]));
        for bad in [
            &b"a\xFF"[..],
            b"\xC3",
            b"\xED\xA0",
            b"\xED\xA0\x80\xED\xB0\x80",
            b"a\0b",
        ] {
            assert_eq!(wide(bad), None, "{bad:x?}");
        }
    }

    #[test]
    fn cau_tim() {
        assert_eq!(query("hoa don", r"D:\Kho"), r#""hoa" "don" path:"D:\Kho""#);
        assert_eq!(query("  a|b  !c ", r"D:\"), r#""a|b" "!c" path:"D:\""#);
    }
}
