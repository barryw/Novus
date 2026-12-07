//@ pass
// The "Library handles" example of src/guide.md, kept in step by hand.
#![allow(unused)]
use amiga_sys::intuition::WindowTag;
use amiga_sys::types as t;
use amiga_sys::{Intuition, OpenError, Tags};

fn show(title: &core::ffi::CStr) -> Result<(), OpenError> {
    let intuition = Intuition::open(37)?;
    // A reviewed method: the window closes when dropped.
    let Some(window) = intuition.OpenWindowTagList(&[WindowTag::Title(title), WindowTag::Width(320), WindowTag::CloseGadget(true)]) else {
        return Ok(());
    };
    if let Some(v39) = intuition.v39() {
        // The busy pointer exists from V39 on.
        v39.SetWindowPointerA(&window, true, false);
    }
    let tags = Tags::new()
        .tag(t::GA_Text, title)
        .tag(t::GA_Width, 320u32)
        .tag(t::GA_Immediate, true);
    // SAFETY: a public class by name; the tag list and its text outlive the
    // object, which is in no window and disposed of once.
    unsafe {
        if let Some(button) = intuition.NewObjectA(None, c"frbuttonclass", &tags) {
            intuition.DisposeObject(button.as_ptr());
        }
    }
    intuition.CloseWindow(window);
    Ok(())
}

fn main() {}
