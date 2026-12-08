//@ fail: borrow of moved value: `columns`
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Exec, Intuition, Layout, Listbrowser};
use amiga_sys::intuition::{Attr, BoxAttr, Class, ClassKind, EasyStruct, Handle, Labels, Method, Object, ObjectTag, Orientation, Position, StringAttr, SysRequest, Window, WindowTag};
use core::ptr::NonNull;

fn check<'a>(intuition: &'a Intuition, listbrowser: &'a Listbrowser) {
    use amiga_sys::listbrowser::ColumnTag;
    let columns = listbrowser.v45().unwrap().AllocLBColumnInfoA(&[&[ColumnTag::LBCIA_Title(c"Name")]]).unwrap();
    let gadget = intuition.NewObjectA(listbrowser.LISTBROWSER_GetClass().unwrap(), [ObjectTag::LISTBROWSER_ColumnInfo(columns)]);
    // The gadget owns the column information now.
    let _ = columns.columns();
}
fn main() {}
