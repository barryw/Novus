//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check(listbrowser: &Listbrowser, name: &core::ffi::CStr) -> Option<NonNull<t::Node>> {
    use amiga_sys::listbrowser::{ColumnInfo, ColumnTag, NodeTag};
    let class: Option<amiga_sys::intuition::Class<'_>> = listbrowser.LISTBROWSER_GetClass();
    let mut rows: amiga_sys::listbrowser::List<'_> = listbrowser.NewList()?;
    let mut row = listbrowser.AllocListBrowserNodeA(&[name, c"1"])?;
    listbrowser.SetListBrowserNodeAttrsA(&mut row, &[NodeTag::LBNA_UserData(7), NodeTag::LBNA_Selected(false)]);
    let _: Result<(), amiga_sys::listbrowser::Node<'_>> = rows.AddTail(row);
    let (_, _): (Option<u32>, usize) = (rows.user_data(0), rows.columns());
    // The guard borrows the library, not the temporary level handle.
    let info: ColumnInfo<'_> = listbrowser.v45()?.AllocLBColumnInfoA(&[&[ColumnTag::LBCIA_Title(name), ColumnTag::LBCIA_Weight(60)], &[ColumnTag::LBCIA_SortArrow(true)]])?;
    let (_, _): (u16, NonNull<t::ColumnInfo>) = (info.columns(), info.as_raw());
    listbrowser.v45()?.FreeLBColumnInfo(info);
    let node = listbrowser.AllocListBrowserNodeA(&[name, c"1024"])?;
    let raw: NonNull<t::Node> = node.as_raw();
    listbrowser.FreeListBrowserNode(node);
    let columns = [name; 3];
    let kept = listbrowser.AllocListBrowserNodeA(&columns[..2])?.into_raw();
    // SAFETY: compile-only.
    let again = unsafe { amiga_sys::listbrowser::Node::from_raw(listbrowser, kept) };
    drop(again);
    if let Some(v45) = listbrowser.v45() {
        // SAFETY: compile-only.
        unsafe { v45.ListBrowserClearAll(None) };
    }
    Some(raw)
}
fn main() {}
