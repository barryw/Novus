//@ fail: cannot move out of `request` because it is borrowed
#![allow(unused)]
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec, request: DeviceRequest<'_, Unit>) {
    let device = request.device();
    exec.CloseDevice(request);
    let mut now = t::timeval { tv_secs: 0, tv_micro: 0 };
    device.GetSysTime(&mut now);
}
fn main() {}
