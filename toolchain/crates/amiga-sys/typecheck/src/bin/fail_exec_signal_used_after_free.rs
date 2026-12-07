//@ fail: borrow of moved value: `signal`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let signal = exec.AllocSignal(-1).unwrap();
    exec.FreeSignal(signal);
    let _ = exec.Wait(signal.mask());
}
fn main() {}
