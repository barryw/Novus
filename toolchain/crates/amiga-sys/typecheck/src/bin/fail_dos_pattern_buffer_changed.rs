//@ fail: cannot assign to `tokens[_]` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let mut tokens = [0u8; 32];
    let (pattern, _) = dos.ParsePattern(c"#?", &mut tokens).unwrap();
    tokens[0] = 0x82;
    let _ = dos.MatchPattern(&pattern, c"x");
}
fn main() {}
