//@ fail: cannot borrow `*menus` as mutable, as it is behind a `&` reference
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Exec, Gadtools, Graphics, Intuition};
use amiga_sys::gadtools::{BevelTag, Frame, Freedom, Gadget, GadgetList, GadgetTag, GetTag, IMsg, Kind, MenuItem, MenuTag, Menus, NewGadget, NewMenu, Place, Refresh, VisualInfo, NM_BARLABEL};
use amiga_sys::intuition::{FULLMENUNUM, ITEMNUM, MENUNUM, SHIFTITEM, SHIFTMENU, SHIFTSUB, SUBNUM, Screen, TextAttr, Window, WindowTag};
use core::ptr::NonNull;

fn check(intuition: &Intuition, window: &Window<'_>) {
    let menus = window.menu_strip().unwrap();
    menus.item_mut(0).unwrap().set_next_select(t::MENUNULL as u16);
}
fn main() {}
