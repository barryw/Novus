//! AmigaOS-specific byte access for [`OsStr`](crate::ffi::OsStr) and
//! [`OsString`](crate::ffi::OsString).
//!
//! Bytes are Rust's internal `OsStr` encoding. Valid UTF-8 names are converted
//! to Latin-1 at the AmigaOS boundary; these bytes are not always native bytes.

#[path = "../unix/ffi/os_str.rs"]
mod os_str;

pub use self::os_str::{OsStrExt, OsStringExt};
