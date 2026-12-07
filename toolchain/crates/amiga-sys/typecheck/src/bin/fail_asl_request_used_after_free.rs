//@ fail: borrow of moved value: `request`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

use amiga_sys::asl::RequestType;

fn check(asl: &Asl) {
    let request = asl.AllocAslRequest(RequestType::File).unwrap();
    asl.FreeAslRequest(request);
    let _ = request.as_raw();
}
fn main() {}
