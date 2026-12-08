//@ fail: types differ in mutability
#![allow(unused)]
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec, request: DeviceRequest<'_, Unit>) {
    let _ = exec.SendIO(&request, Command::GetSysTime);
}
fn main() {}
