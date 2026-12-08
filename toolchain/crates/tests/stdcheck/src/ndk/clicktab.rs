//! `clicktab.gadget`: tab nodes.

use super::reaction::{free_memory, load};
use crate::Check;
use amiga_sys::types as t;
use amiga_sys::Clicktab;

pub fn check() -> Check {
    let Some(_loaded) = load(c"gadgets/clicktab.gadget") else { return Ok(()) };
    let clicktab = Clicktab::open(0).map_err(|error| error.to_string())?;
    let text = c"General";
    let node = clicktab.AllocClickTabNodeA(text, 7).ok_or("AllocClickTabNodeA failed")?;
    // The text is not read back: clicktab.gadget 47 keeps a copy and reports
    // a pointer of its own, which the Autodoc does not describe.
    let mut number = 0u32;
    let mut tags = [
        t::TagItem { ti_Tag: t::TNA_Number, ti_Data: &raw mut number as u32 },
        t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
    ];
    // SAFETY: the node is live; the one tag points to a writable ULONG.
    unsafe { clicktab.GetClickTabNodeAttrsA(node.as_raw(), tags.as_mut_ptr()) };
    ensure!(number as u16 == 7);
    let raw = node.into_raw();
    // SAFETY: the node came from this library and is in no list; its text is a copy `into_raw` left alive.
    let node = unsafe { amiga_sys::clicktab::Node::from_raw(&clicktab, raw) };
    ensure!(node.as_raw() == raw);
    clicktab.FreeClickTabNode(node);
    let before = free_memory();
    for _ in 0..10_000 {
        ensure!(clicktab.AllocClickTabNodeA(text, -1).is_some());
    }
    ensure!(before.saturating_sub(free_memory()) < 32 * 1024);
    Ok(())
}
