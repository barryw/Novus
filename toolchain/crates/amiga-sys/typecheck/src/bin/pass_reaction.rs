//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Chooser, Clicktab, Colorwheel, Datebrowser, Listbrowser, Radiobutton};
use core::ptr::NonNull;

fn check() -> Result<(), amiga_sys::OpenError> {
    // Every class getter is a safe method returning a checked pointer.
    let classes: [Option<NonNull<t::Class>>; 10] = [
        amiga_sys::Window::open(0)?.WINDOW_GetClass(),
        amiga_sys::Layout::open(0)?.LAYOUT_GetClass(),
        amiga_sys::Layout::open(0)?.PAGE_GetClass(),
        amiga_sys::Button::open(0)?.BUTTON_GetClass(),
        amiga_sys::string::Library::open(0)?.STRING_GetClass(),
        amiga_sys::Label::open(0)?.LABEL_GetClass(),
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
