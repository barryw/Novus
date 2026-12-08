//@ fail: cannot move out of `font` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Exec, Gadtools, Graphics, Intuition};
use amiga_sys::gadtools::{BevelTag, Frame, Freedom, Gadget, GadgetList, GadgetTag, GetTag, IMsg, Kind, MenuItem, MenuTag, Menus, NewGadget, NewMenu, Place, Refresh, VisualInfo, NM_BARLABEL};
use amiga_sys::intuition::{FULLMENUNUM, ITEMNUM, MENUNUM, SHIFTITEM, SHIFTMENU, SHIFTSUB, SUBNUM, Screen, TextAttr, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, gadtools: &Gadtools, gfx: &Graphics) {
    let screen = intuition.LockPubScreen(None).unwrap();
    let vi = gadtools.GetVisualInfoA(&screen).unwrap();
    let mut window = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen)]).unwrap();
    let font = gfx.OpenFont(c"topaz.font", 8, 0, 0).unwrap();
    let rp = window.rport(gfx);
    gfx.SetFont(&rp, &font);
    gfx.CloseFont(font);
    gfx.Text(&rp, b"text");
}
fn main() {}
