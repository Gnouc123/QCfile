//! Nối với dịch vụ QCsearch, hỏi một lượt rồi đóng ngay: dịch vụ chỉ có bốn chỗ nối.

use std::{
    fs::File,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::{
        CloseHandle, ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, HANDLE, WAIT_TIMEOUT, WIN32_ERROR,
    },
    Storage::FileSystem::{
        FILE_FLAG_OVERLAPPED, FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_WRITE_DATA, ReadFile,
        SECURITY_IDENTIFICATION, SYNCHRONIZE, WriteFile,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
        Threading::CreateEventW,
    },
};

use super::message::{Answer, Ask, Hit, LONGEST, MOST, body_len, decode, encode};

pub const NAME: &str = r"\\.\pipe\QCsearch";
/// Mọi tên được mở phải bắt đầu bằng chuỗi này, nên không bao giờ mở nhầm file trên ổ đĩa.
const PREFIX: &str = r"\\.\pipe\";
/// Số thứ tự của ba câu hỏi.
const SCOPE: u32 = 1;
const STATUS: u32 = 2;
const SEARCH: u32 = 3;

pub struct Reply {
    /// Số mục QCsearch tìm thấy, có thể nhiều hơn số mục gửi sang.
    pub total: u64,
    pub hits: Vec<Hit>,
    /// Chữ của các ổ mà QCsearch đã biết đủ.
    pub ready: Vec<char>,
    /// Các thư mục QCsearch không xem.
    pub excluded: Vec<String>,
}

struct Event(HANDLE);

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: handle do CreateEventW tạo, đóng đúng một lần.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Pipe<'a> {
    file: File,
    event: Event,
    stop: &'a AtomicBool,
    until: Instant,
}

impl Pipe<'_> {
    /// Bắt đầu một lần đọc hay ghi rồi chờ nó xong. `None` là lỗi, quá hạn hoặc được bảo dừng.
    fn transfer(
        &self,
        start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> Option<usize> {
        let pipe = HANDLE(self.file.as_raw_handle());
        let mut state = OVERLAPPED {
            hEvent: self.event.0,
            ..Default::default()
        };
        let mut count = 0;
        if let Err(error) = start(pipe, &raw mut state)
            && error.code() != ERROR_IO_PENDING.to_hresult()
        {
            return None;
        }
        loop {
            let left = self.until.saturating_duration_since(Instant::now());
            // Thức dậy đều đều để xem có được bảo dừng không.
            let wait = left.min(Duration::from_millis(20)).as_millis() as u32;
            // SAFETY: `state` sống tới khi thao tác kết thúc: chỉ rời hàm này khi nó đã xong.
            let result =
                unsafe { GetOverlappedResultEx(pipe, &raw const state, &mut count, wait, false) };
            match result {
                Ok(()) => return (count > 0).then_some(count as usize),
                Err(error)
                    if error.code() == WIN32_ERROR(WAIT_TIMEOUT.0).to_hresult()
                        || error.code() == ERROR_IO_INCOMPLETE.to_hresult() => {}
                Err(_) => return None,
            }
            if left.is_zero() || self.stop.load(Ordering::Relaxed) {
                // SAFETY: Windows còn giữ bộ đệm và `state` tới khi thao tác kết thúc, nên hủy rồi
                // phải chờ.
                unsafe {
                    let _ = CancelIoEx(pipe, Some(&raw const state));
                    let _ = GetOverlappedResult(pipe, &raw const state, &mut count, true);
                }
                return None;
            }
        }
    }

    fn write(&self, mut data: &[u8]) -> Option<()> {
        while !data.is_empty() {
            // SAFETY: `data` sống tới khi `transfer` trả về, lúc đó thao tác đã kết thúc.
            let done = self.transfer(|pipe, state| unsafe {
                WriteFile(pipe, Some(data), None, Some(state))
            })?;
            data = data.get(done..)?;
        }
        Some(())
    }

    fn read(&self, buffer: &mut [u8]) -> Option<usize> {
        // SAFETY: như `write`.
        self.transfer(|pipe, state| unsafe { ReadFile(pipe, Some(buffer), None, Some(state)) })
    }
}

/// Gửi ba câu hỏi, nhận đủ ba câu trả lời trước `until`. Lỗi gì cũng là `None`: không có QCsearch, nó
/// đang bận, trả lời chậm hay trả lời lạ thì app tự tìm.
pub fn ask(name: &str, text: &str, stop: &AtomicBool, until: Instant) -> Option<Reply> {
    if !name.starts_with(PREFIX) || text.len() > LONGEST {
        return None;
    }
    // Chỉ cho bên kia biết mình là ai, không cho mượn quyền: tên pipe có thể bị app khác giả.
    let file = File::options()
        .access_mode((FILE_READ_DATA | FILE_WRITE_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE).0)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OVERLAPPED.0)
        .security_qos_flags(SECURITY_IDENTIFICATION.0)
        .open(name)
        .ok()?;
    let pipe = Pipe {
        file,
        // SAFETY: đóng ở `drop`.
        event: Event(unsafe { CreateEventW(None, true, false, None) }.ok()?),
        stop,
        until,
    };
    let search = Ask::Search {
        limit: MOST,
        utc_offset: 0, // Chỉ dùng cho câu tìm có ngày.
        text,
    };
    let packets = [
        encode(SCOPE, &Ask::Scope),
        encode(STATUS, &Ask::Status),
        encode(SEARCH, &search),
    ];
    pipe.write(&packets.concat())?;

    let (mut files, mut drives, mut scope) = (None, None, None);
    let mut got: Vec<u8> = Vec::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        while let Some((head, rest)) = got.split_first_chunk::<4>() {
            let length = body_len(*head)?;
            let Some(body) = rest.get(..length) else {
                break;
            };
            match decode(body)? {
                (SEARCH, Answer::Files { total, hits }) => files = Some((total, hits)),
                (STATUS, Answer::Drives(found)) => drives = Some(found),
                (SCOPE, Answer::Scope { excluded }) => scope = Some(excluded),
                _ => return None,
            }
            got.drain(..4 + length);
        }
        if files.is_some() && drives.is_some() && scope.is_some() {
            break;
        }
        let count = pipe.read(&mut buffer)?;
        got.extend(&buffer[..count]);
    }
    let (total, hits) = files?;
    Some(Reply {
        total,
        hits,
        ready: drives?
            .into_iter()
            .filter_map(|(letter, state)| (state == 1).then_some(letter))
            .collect(),
        excluded: scope?,
    })
}
