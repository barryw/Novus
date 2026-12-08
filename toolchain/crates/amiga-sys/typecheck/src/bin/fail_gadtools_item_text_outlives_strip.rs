//@ fail: cannot borrow `window` as mutable because it is also borrowed as immutable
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
    let mut menus = gadtools.CreateMenusA(&[NewMenu::new(t::NM_TITLE as u8, c"Project", None, 0, 0, 0), NewMenu::new(t::NM_ITEM as u8, c"Quit", None, 0, 0, 0), NewMenu::END], &[]).unwrap();
    gadtools.LayoutMenusA(&mut menus, &vi, &[]);
    intuition.SetMenuStrip(&mut window, menus);
    let text = intuition.ItemAddress(window.menu_strip().unwrap(), 0).unwrap().text();
    drop(intuition.ClearMenuStrip(&mut window));
    let label = text.unwrap().to_bytes();
}
fn main() {}
