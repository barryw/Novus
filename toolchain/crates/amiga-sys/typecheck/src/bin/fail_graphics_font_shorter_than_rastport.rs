//@ fail: `font` does not live long enough
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags};
use amiga_sys::graphics::{BitMap, ColorMap, Precision, RastPort, Region, TextFont};
use core::ptr::NonNull;

fn check(gfx: &Graphics, window: NonNull<t::Window>) {
    // SAFETY: compile-only.
    let rp = unsafe { RastPort::from_raw(gfx, NonNull::new((*window.as_ptr()).RPort).unwrap()) };
    {
        let font = gfx.OpenFont(c"topaz.font", 8, 0, 0).unwrap();
        gfx.SetFont(&rp, &font);
    }
    gfx.Text(&rp, b"with a closed font");
}
fn main() {}
