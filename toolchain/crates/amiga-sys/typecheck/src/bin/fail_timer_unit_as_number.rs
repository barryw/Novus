//@ fail: the trait bound `u32: amiga_sys::exec::Unit` is not satisfied
#![allow(unused)]
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec, request: IORequest<'_, t::timerequest>) {
    let _ = exec.OpenDevice(t::UNIT_VBLANK, request);
}
fn main() {}
