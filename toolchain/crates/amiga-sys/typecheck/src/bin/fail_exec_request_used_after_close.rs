//@ fail: borrow of moved value: `request`
#![allow(unused)]
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec, mut request: DeviceRequest<'_, Unit>) {
    let closed = exec.CloseDevice(request);
    let _ = exec.SendIO(&mut request, Command::GetSysTime);
}
fn main() {}
