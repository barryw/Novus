//@ fail: use of moved value: `port`
#![allow(unused)]
use amiga_sys::exec::{DeviceRequest, IORequest};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let port = exec.CreateMsgPort().unwrap();
    let request = exec.CreateIORequest::<t::timerequest>(port).unwrap();
    exec.DeleteMsgPort(port);
}
fn main() {}
