//@ fail: no field `tr_time`
#![allow(unused)]
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(request: &mut DeviceRequest<'_, Unit>) {
    // The request is the device's while it is in progress: no field is reached without `read`.
    request.tr_time.tv_secs = 1;
}
fn main() {}
