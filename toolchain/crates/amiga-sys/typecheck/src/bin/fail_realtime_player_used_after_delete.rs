//@ fail: borrow of moved value: `player`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Amigaguide, Datatypes, Dos, Exec, Lowlevel, Nonvolatile, Realtime, Tags};
use core::ptr::NonNull;

use amiga_sys::realtime::{ConductorState, NewPlayer};
fn check(realtime: &Realtime) {
    let player = realtime.CreatePlayerA(&NewPlayer::default()).unwrap();
    realtime.DeletePlayer(player);
    let _ = realtime.SetConductorState(&player, ConductorState::Stopped, 0);
}
fn main() {}
