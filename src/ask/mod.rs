//! Hỏi QCsearch, app tìm file đã có sẵn danh sách cả ổ đĩa, để khỏi đi từng thư mục con. Chỉ hỏi.

pub mod message;
#[cfg(windows)]
pub mod pipe;
pub mod rules;
