//@ fail: cannot be shared between threads safely
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &'static Exec) {
    let signal = exec.AllocSignal(-1).unwrap();
    std::thread::spawn(move || drop(signal));
}
fn main() {}
