//@ fail: cannot move out of `screen` because it is borrowed
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Exec, Gadtools, Intuition};
use amiga_sys::gadtools::{BevelTag, Frame, Freedom, Gadget, GadgetList, GadgetTag, GetTag, IMsg, Kind, MenuItem, MenuTag, Menus, NewGadget, NewMenu, Place, Refresh, VisualInfo, NM_BARLABEL};
use amiga_sys::intuition::{FULLMENUNUM, ITEMNUM, MENUNUM, SHIFTITEM, SHIFTMENU, SHIFTSUB, SUBNUM, MenuStrip, Screen, TextAttr, Window, WindowGadgets, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, gadtools: &Gadtools) {
    let screen = intuition.LockPubScreen(None).unwrap();
    let vi = gadtools.GetVisualInfoA(&screen).unwrap();
    let window = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen)]).unwrap();
    drop(window);
    intuition.UnlockPubScreen(screen);
    gadtools.FreeVisualInfo(vi);
}
fn main() {}
