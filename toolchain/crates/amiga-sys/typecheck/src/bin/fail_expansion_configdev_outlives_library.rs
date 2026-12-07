//@ fail: `expansion` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::dos::{Access, ConsoleMode, OpenMode, SeekFrom};
use core::ptr::NonNull;
use amiga_sys::Expansion;

fn check() -> u32 {
    let board;
    {
        let expansion = Expansion::open(37).unwrap();
        board = expansion.FindConfigDev(None, -1, -1);
    }
    board.map_or(0, |board| board.get().cd_BoardSize)
}
fn main() {}
