//@ fail: `asl` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

use amiga_sys::asl::RequestType;

fn check() {
    let request;
    {
        let asl = Asl::open(37).unwrap();
        request = asl.AllocAslRequest(RequestType::File);
    }
    drop(request);
}
fn main() {}
