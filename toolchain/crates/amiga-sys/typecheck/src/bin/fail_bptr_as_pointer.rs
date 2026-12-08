//@ fail: the trait bound `BPTR: IntoMutPtr<amiga_sys::types::MsgPort>` is not satisfied
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(dos: &Dos, lock: t::BPTR) {
    let _ = unsafe { dos.ReadLink(lock, lock, None, core::ptr::null_mut(), 0) };
}
fn main() {}
