//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check() -> Result<(), amiga_sys::OpenError> {
    // The getters of the classes with typed tags give a class for NewObjectA,
    // the others a checked pointer.
    let typed: [Option<amiga_sys::intuition::Class<'_>>; 4] = [
        amiga_sys::Checkbox::open(0)?.CHECKBOX_GetClass(),
        amiga_sys::Integer::open(0)?.INTEGER_GetClass(),
        amiga_sys::Slider::open(0)?.SLIDER_GetClass(),
        amiga_sys::Getfile::open(0)?.GETFILE_GetClass(),
    ];
    let classes: [Option<NonNull<t::Class>>; 4] = [
        amiga_sys::Arexx::open(0)?.AREXX_GetClass(),
        amiga_sys::Texteditor::open(0)?.TEXTEDITOR_GetClass(),
        amiga_sys::Virtual::open(0)?.VIRTUAL_GetClass(),
        amiga_sys::Requester::open(0)?.REQUESTER_GetClass(),
    ];
    let layout = amiga_sys::Layout::open(0)?;
    let mut limits = t::LayoutLimits { MinWidth: 0, MinHeight: 0, MaxWidth: 0, MaxHeight: 0 };
    let gadget: Option<NonNull<t::Gadget>> = None;
    // SAFETY: compile-only.
    unsafe { layout.LayoutLimits(gadget, &mut limits, None, None) };
    Ok(())
}
fn main() {}
