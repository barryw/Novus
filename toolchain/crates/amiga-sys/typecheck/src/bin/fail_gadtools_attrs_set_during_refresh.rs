//@ fail: cannot borrow `window` as immutable because it is also borrowed as mutable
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
    let mut list = gadtools.CreateContext().unwrap();
    let ng = NewGadget { ng_LeftEdge: 0, ng_TopEdge: 0, ng_Width: 10, ng_Height: 10, ng_GadgetText: None, ng_TextAttr: screen.font().unwrap(), ng_GadgetID: 1, ng_Flags: 0, ng_VisualInfo: &vi, ng_UserData: 0 };
    let button = gadtools.CreateGadgetA(Kind::Button, &mut list, &ng, &[]).unwrap();
    intuition.AddGList(&mut window, list, !0);
    let refresh = gadtools.GT_BeginRefresh(&mut window);
    gadtools.GT_SetGadgetAttrsA(&button, &window, &[GadgetTag::GA_Disabled(true)]);
    gadtools.GT_EndRefresh(refresh);
}
fn main() {}
