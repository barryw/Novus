//@ fail: is unsafe and requires unsafe
#![allow(unused)]
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(request: &DeviceRequest<'_, Unit>) {
    (*request.as_raw().as_ptr()).tr_node.io_Command = t::TR_SETSYSTIME as u16;
}
fn main() {}
