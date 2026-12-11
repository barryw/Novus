//@ fail: borrow of moved value: `app_icon`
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
    let Ok(app_icon) = workbench.AddAppIconA(0, 0, c"icon", &port, image) else { return };
    workbench.RemoveAppIcon(app_icon);
    let _ = app_icon.as_raw();
}
fn main() {}
