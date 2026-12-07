//@ fail: cannot borrow `menus` as mutable because it is also borrowed as immutable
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
    let array = [NewMenu::new(t::NM_TITLE as u8, c"Project", None, 0, 0, 0), NewMenu::new(t::NM_ITEM as u8, c"Quit", None, 0, 0, 0), NewMenu::END];
    let mut menus = gadtools.CreateMenusA(&array, &[]).unwrap();
    gadtools.LayoutMenusA(&mut menus, &vi, &[]);
    let strip = intuition.SetMenuStrip(&window, &menus).unwrap();
    menus.item_mut(FULLMENUNUM(0, 0, t::NOSUB as u16)).unwrap().set_flags(t::CHECKED as u16);
    intuition.ClearMenuStrip(strip);
}
fn main() {}
