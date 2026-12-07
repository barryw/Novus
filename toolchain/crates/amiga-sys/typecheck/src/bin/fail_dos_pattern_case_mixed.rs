//@ fail: expected `&Pattern<'_>`, found `&PatternNoCase<'_>`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, DateFormat, DosObjectType, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check(dos: &Dos) {
    let mut tokens = [0u8; 32];
    let (pattern, _) = dos.ParsePatternNoCase(c"#?", &mut tokens).unwrap();
    let _ = dos.MatchPattern(&pattern, c"x");
}
fn main() {}
