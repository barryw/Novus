//@ fail: cannot borrow `object` as mutable because it is also borrowed as immutable
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Icon, Intuition, Workbench};
use amiga_sys::dos::{Access, Lock};
use amiga_sys::icon::{DiskObject, IconType};
use amiga_sys::intuition::{Window, WindowTag};
use amiga_sys::wb::{AppIcon, AppMenuItem, AppMessage, AppPort, AppWindow, Update, WBArg};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(icon: &Icon) {
    let mut object = icon.GetDiskObject(c"SYS:Disk").unwrap();
    let first = object.do_ToolTypes().next();
    object.set_do_ToolTypes(&[c"A=1"]);
    let _ = first;
}
fn main() {}
