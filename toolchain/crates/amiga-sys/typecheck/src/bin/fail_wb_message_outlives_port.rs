//@ fail: cannot move out of `port` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Icon, Intuition, Workbench};
use amiga_sys::dos::{Access, Lock};
use amiga_sys::icon::{DiskObject, IconType};
use amiga_sys::intuition::{Window, WindowTag};
use amiga_sys::wb::{AppIcon, AppMenuItem, AppMessage, AppPort, AppWindow, Update, WBArg};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(exec: &Exec) {
    let port = exec.CreateMsgPort().and_then(AppPort::new).unwrap();
    let message = port.get_msg().unwrap();
    drop(port);
    let _ = message.am_ID();
}
fn main() {}
