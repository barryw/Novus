//@ fail: cannot move out of `gadgets` because it is borrowed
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
    let list = gadtools.CreateContext().unwrap();
    let ng = NewGadget { ng_LeftEdge: 0, ng_TopEdge: 0, ng_Width: 10, ng_Height: 10, ng_GadgetText: None, ng_TextAttr: screen.font().unwrap(), ng_GadgetID: 1, ng_Flags: 0, ng_VisualInfo: &vi, ng_UserData: 0 };
    let button = gadtools.CreateGadgetA(Kind::Button, &list, &ng, &[]).unwrap();
    let gadgets = intuition.AddGList(&window, &list, !0).unwrap();
    let message = gadtools.GT_GetIMsg(&gadgets);
    intuition.RemoveGList(gadgets);
    drop(message);
}
fn main() {}
