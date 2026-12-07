//@ fail: `realtime` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::realtime::NewPlayer;
fn check() {
    let player;
    {
        let realtime = Realtime::open(37).unwrap();
        player = realtime.CreatePlayerA(&NewPlayer::default());
    }
    drop(player);
}
fn main() {}
