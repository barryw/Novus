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

fn check(exec: &Exec, icon: &Icon, workbench: &Workbench) {
    let port = exec.CreateMsgPort().and_then(AppPort::new).unwrap();
    let image = icon.GetDefDiskObject(IconType::Tool).unwrap();
    let app_icon = workbench.AddAppIconA(0, 0, c"icon", &port, image);
    drop(port);
    drop(app_icon);
}
fn main() {}
