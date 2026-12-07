//@ fail: IntoMutPtr<amiga_sys::types::Window>` is not satisfied
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(intuition: &Intuition, screen: NonNull<t::Screen>) {
    unsafe { intuition.ActivateWindow(screen) };
}
fn main() {}
