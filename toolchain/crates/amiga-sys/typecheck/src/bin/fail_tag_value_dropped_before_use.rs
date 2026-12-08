//@ fail: `title` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(utility: &amiga_sys::Utility) {
    let tags;
    {
        let title = std::ffi::CString::new("gone").unwrap();
        tags = Tags::new().tag(t::GA_Text, title.as_c_str());
    }
    let _ = unsafe { utility.CloneTagItems(&tags) };
}
fn main() {}
