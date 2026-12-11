//@ fail: borrow of moved value: `item`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Icon, Intuition, Workbench};
use amiga_sys::dos::{Access, Lock};
use amiga_sys::icon::{DiskObject, IconType};
use amiga_sys::intuition::{Window, WindowTag};
use amiga_sys::wb::{AppIcon, AppMenuItem, AppMessage, AppPort, AppWindow, Update, WBArg};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(exec: &Exec, workbench: &Workbench) {
    let port = exec.CreateMsgPort().and_then(AppPort::new).unwrap();
    let item = workbench.AddAppMenuItemA(0, 0, c"item", &port).unwrap();
    workbench.RemoveAppMenuItem(item);
    let _ = item.as_raw();
}
fn main() {}
