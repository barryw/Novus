//@ fail: cannot move out of `object` because it is borrowed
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
    let object = icon.GetDiskObject(c"SYS:Disk").unwrap();
    let tool = object.do_DefaultTool();
    icon.FreeDiskObject(object);
    let _ = tool;
}
fn main() {}
