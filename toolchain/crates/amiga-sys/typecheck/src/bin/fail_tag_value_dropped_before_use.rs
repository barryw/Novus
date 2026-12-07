//@ fail: `title` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use core::ptr::NonNull;

fn check(intuition: &Intuition) {
    let tags;
    {
        let title = std::ffi::CString::new("gone").unwrap();
        tags = Tags::new().tag(t::WA_Title, title.as_c_str());
    }
    let _ = unsafe { intuition.OpenWindowTagList(None, &tags) };
}
fn main() {}
