//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::realtime::NewPlayer;
fn check(realtime: &Realtime) {
    let player = realtime.CreatePlayerA(&NewPlayer::default()).unwrap();
    let _ = realtime.SetConductorState(&player, t::CONDSTATE_RUNNING, 0);
}
fn main() {}
