//! The Z-machine's screen, portable: the text model of versions 1 to 5 on a
//! [`Terminal`](crate::host::Terminal), version 6's frame of pens on a
//! [`Surface`](crate::host::Surface), ANSI consoles as terminals, and sound
//! effects on a [`Speaker`](crate::host::Speaker).

pub mod ansi;
pub mod blorb;
pub mod font3;
pub mod screen;
pub mod sound;
pub mod v6;
