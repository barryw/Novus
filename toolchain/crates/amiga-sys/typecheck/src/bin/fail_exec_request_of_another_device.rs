//@ fail: mismatched types
#![allow(unused)]
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec, request: IORequest<'_, t::IOStdReq>) {
    // timer.device takes a timerequest, which is longer than an IOStdReq is laid out for.
    let _ = exec.OpenDevice(Unit::VBlank, request);
}
fn main() {}
