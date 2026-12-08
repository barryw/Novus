//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec, request: NonNull<t::timerequest>) {
    let _ = exec.WaitIO(request);
}
fn main() {}
