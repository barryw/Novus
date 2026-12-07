//@ fail: cannot be sent between threads safely
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(dos: Dos) {
    std::thread::spawn(move || drop(dos));
}
fn main() {}
