//@ fail: From<&[TagItem; 1]>` is not satisfied
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(utility: &amiga_sys::Utility) {
    let tags = [t::TagItem { ti_Tag: t::GA_Width, ti_Data: 320 }];
    let _ = unsafe { utility.CloneTagItems(&tags) };
}
fn main() {}
