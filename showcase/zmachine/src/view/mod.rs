//! The Z-machine's screen, portable: the text model of versions 1 to 5 on a
//! [`Terminal`](crate::host::Terminal), version 6's frame of pens on a
//! [`Surface`](crate::host::Surface), and ANSI consoles as terminals.

pub mod ansi;
pub mod blorb;
pub mod screen;
pub mod v6;
