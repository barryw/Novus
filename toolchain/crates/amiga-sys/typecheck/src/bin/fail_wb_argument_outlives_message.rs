//@ fail: cannot move out of `message` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Icon, Intuition, Workbench};
use amiga_sys::dos::{Access, Lock};
use amiga_sys::icon::{DiskObject, IconType};
use amiga_sys::intuition::{Window, WindowTag};
use amiga_sys::wb::{AppIcon, AppMenuItem, AppMessage, AppPort, AppWindow, Update, WBArg};
use core::ffi::CStr;
use core::ptr::NonNull;

fn check(port: &AppPort<'_>, dos: &Dos) {
    let message = port.get_msg().unwrap();
    let argument = message.am_ArgList(dos).next().unwrap();
    message.reply();
    let _ = dos.Info(argument.wa_Lock().unwrap());
}
fn main() {}
