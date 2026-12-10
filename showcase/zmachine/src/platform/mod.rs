//! The machines the interpreter runs on. Each one implements the traits of
//! [`crate::host`] and provides the same functions:
//!
//! - `console()`: the window the program was started in, as a [`Console`](crate::host::Console).
//! - `screen(columns, colours, mouse, version6, typed, body)`: a screen of
//!   the program's own, as a [`Device`](crate::host::Device), for as long as
//!   `body` runs.
//! - `speaker()`: sampled sound, as a [`Speaker`](crate::host::Speaker), if
//!   the machine can play it now.
//! - `encode` and `decode`: text to and from the machine's character set,
//!   and `encodable`: whether a character is in it.
//!
//! [`Files`], [`Stdio`] and [`entropy`] come from Rust's standard library,
//! which both machines here have.

mod stdlib;
pub use stdlib::{Files, Stdio, entropy};

#[cfg(target_os = "amigaos")]
mod amiga;
#[cfg(target_os = "amigaos")]
use amiga as machine;
#[cfg(not(target_os = "amigaos"))]
mod hosted;
#[cfg(not(target_os = "amigaos"))]
use hosted as machine;

pub use machine::{console, encodable, screen, speaker};
use machine::{decode, encode};
