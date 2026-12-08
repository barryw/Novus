//@ fail: cannot be shared between threads safely
#![allow(unused)]
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(request: DeviceRequest<'static, Unit>) {
    std::thread::spawn(move || drop(request));
}
fn main() {}
