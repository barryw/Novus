//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let signal = exec.AllocSignal(-1).unwrap();
    let _ = exec.Wait(signal.number());
}
fn main() {}
