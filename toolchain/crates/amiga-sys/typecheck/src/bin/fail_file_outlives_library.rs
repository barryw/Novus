//@ fail: `dos` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check() {
    let file;
    {
        let dos = Dos::open(37).unwrap();
        file = dos.Open(c"RAM:x", OpenMode::New);
    }
    drop(file);
}
fn main() {}
