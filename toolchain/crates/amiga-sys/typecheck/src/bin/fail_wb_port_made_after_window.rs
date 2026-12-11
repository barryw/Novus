//@ fail: `port` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Icon, Intuition, Workbench};
use amiga_sys::dos::{Access, Lock};
use amiga_sys::icon::{DiskObject, IconType};
use amiga_sys::intuition::{Window, WindowTag};
use amiga_sys::wb::{AppIcon, AppMenuItem, AppMessage, AppPort, AppWindow, Update, WBArg};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(exec: &Exec, intuition: &Intuition, workbench: &Workbench) {
    let mut window = intuition.OpenWindowTagList(&[]).unwrap();
    let port = exec.CreateMsgPort().and_then(AppPort::new).unwrap();
    workbench.AddAppWindowA(0, 0, &mut window, &port);
}
fn main() {}
