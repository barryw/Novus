//! `radiobutton.gadget`: label nodes.

use super::reaction::{free_memory, load};
use crate::Check;
use amiga_sys::types as t;
use amiga_sys::Radiobutton;

pub fn check() -> Check {
    let Some(_loaded) = load(c"gadgets/radiobutton.gadget") else { return Ok(()) };
    let radiobutton = Radiobutton::open(0).map_err(|error| error.to_string())?;
    let label = c"Stereo";
    for priority in [0, 5, 127, -128, -1] {
        let node = radiobutton.AllocRadioButtonNodeA(priority, label).ok_or("AllocRadioButtonNodeA failed")?;
        let mut read = 0u32;
        let mut tags = [t::TagItem { ti_Tag: t::RBNA_Label, ti_Data: &raw mut read as u32 }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
        // SAFETY: the node is live; the one tag points to a writable ULONG.
        unsafe { radiobutton.GetRadioButtonNodeAttrsA(node.as_raw(), tags.as_mut_ptr()) };
        ensure!(read == label.as_ptr() as u32);
        // SAFETY: the node is live and ln_Pri is a public field of its Node.
        ensure!(unsafe { node.as_raw().as_ref().ln_Pri } == priority);
        // SAFETY: the guard below takes the node over at once.
        let raw = unsafe { node.into_raw() };
        // SAFETY: the node came from this library, is in no list, and its label is static.
        let node = unsafe { amiga_sys::radiobutton::Node::from_raw(&radiobutton, raw) }.ok_or("no memory to list the node")?;
        radiobutton.FreeRadioButtonNode(node);
    }
    let before = free_memory();
    for _ in 0..10_000 {
        ensure!(radiobutton.AllocRadioButtonNodeA(0, label).is_some());
    }
    ensure!(before.saturating_sub(free_memory()) < 32 * 1024);
    // Nodes forgotten are freed when the handle they came from is dropped.
    let second = Radiobutton::open(0).map_err(|error| error.to_string())?;
    super::exit::forgotten("radiobutton nodes", second, 100, |radiobutton| radiobutton.AllocRadioButtonNodeA(0, label).map(std::mem::forget).is_some())?;
    Ok(())
}
