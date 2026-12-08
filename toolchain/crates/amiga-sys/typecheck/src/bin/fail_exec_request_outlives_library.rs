//@ fail: `exec` does not live long enough
#![allow(unused)]
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check() {
    let request;
    {
        let exec = Exec::open(37).unwrap();
        request = exec.CreateMsgPort().and_then(|port| exec.CreateIORequest::<t::timerequest>(port));
    }
    drop(request);
}
fn main() {}
