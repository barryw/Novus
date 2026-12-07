//@ fail: `exec` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;

fn check() {
    let memory;
    {
        let exec = Exec::open(37).unwrap();
        memory = exec.AllocVec(16, 0);
    }
    drop(memory);
}
fn main() {}
