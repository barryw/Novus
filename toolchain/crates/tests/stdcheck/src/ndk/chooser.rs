//! `chooser.gadget`: label nodes.

use super::reaction::{free_memory, load};
use crate::Check;
use amiga_sys::types as t;
use amiga_sys::Chooser;

pub fn check() -> Check {
    let Some(_loaded) = load(c"gadgets/chooser.gadget") else { return Ok(()) };
    let chooser = Chooser::open(0).map_err(|error| error.to_string())?;
    let text = c"Coffee";
    let node = chooser.AllocChooserNodeA(text).ok_or("AllocChooserNodeA failed")?;
    let mut read = 0u32;
    let mut tags = [t::TagItem { ti_Tag: t::CNA_Text, ti_Data: &raw mut read as u32 }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
    // SAFETY: the node is live; the one tag points to a writable ULONG.
    unsafe { chooser.GetChooserNodeAttrsA(node.as_raw(), tags.as_mut_ptr()) };
    // The node shows a copy of the text, which it owns.
    // SAFETY: the attribute is the node's NUL-terminated text.
    ensure!(read != text.as_ptr() as u32 && unsafe { std::ffi::CStr::from_ptr(read as *const _) } == text);
    // Out of its guard and back: the same node.
    let raw = node.into_raw();
    // SAFETY: the node came from this library and is in no list; its text is a copy `into_raw` left alive.
    let node = unsafe { amiga_sys::chooser::Node::from_raw(&chooser, raw) };
    ensure!(node.as_raw() == raw);
    chooser.FreeChooserNode(node);
    // Dropping frees: memory does not run down.
    let before = free_memory();
    for _ in 0..10_000 {
        ensure!(chooser.AllocChooserNodeA(text).is_some());
    }
    ensure!(before.saturating_sub(free_memory()) < 32 * 1024);
    Ok(())
}
