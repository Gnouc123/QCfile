//! QCfile: quản lý file nhẹ cho Windows, chạy cạnh File Explorer.

pub mod ask;
#[cfg(windows)]
pub mod list;
pub mod model;
#[cfg(windows)]
pub mod ops;

#[cfg(windows)]
pub mod ui;
#[cfg(windows)]
pub mod win;
