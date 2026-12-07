//@ pass
// The "Library handles" example of src/guide.md, kept in step by hand.
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Intuition, OpenError, Tags};

fn show(title: &core::ffi::CStr) -> Result<(), OpenError> {
    let intuition = Intuition::open(37)?;
    let tags = Tags::new()
        .tag(t::WA_Title, title)
        .tag(t::WA_Width, 320u32)
        .tag(t::WA_CloseGadget, true);
    // SAFETY: no NewWindow; the tag list and its title outlive the call.
    let Some(window) = (unsafe { intuition.OpenWindowTagList(None, &tags) }) else {
        return Ok(());
    };
    if let Some(v39) = intuition.v39() {
        // SAFETY: the window is open; no tags selects the default pointer.
        unsafe { v39.SetWindowPointerA(window, None) };
    }
    // SAFETY: the window is open and not used again.
    unsafe { intuition.CloseWindow(window) };
    Ok(())
}

fn main() {}
