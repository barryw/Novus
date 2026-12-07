//@ fail: borrow of moved value: `contents`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

use amiga_sys::dos::Access;

fn check(diskfont: &Diskfont, dos: &Dos) {
    let fonts = dos.Lock(c"FONTS:", Access::Read).unwrap();
    let contents = diskfont.NewFontContents(&fonts, c"topaz.font").unwrap();
    diskfont.DisposeFontContents(contents);
    let _ = contents.len();
}
fn main() {}
