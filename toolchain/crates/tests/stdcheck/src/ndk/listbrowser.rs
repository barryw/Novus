//! `listbrowser.gadget`: row nodes.

use super::reaction::{free_memory, load};
use crate::Check;
use amiga_sys::types as t;
use amiga_sys::Listbrowser;

pub fn check() -> Check {
    let Some(_loaded) = load(c"gadgets/listbrowser.gadget") else { return Ok(()) };
    let listbrowser = Listbrowser::open(0).map_err(|error| error.to_string())?;
    let text = [c"Startup-Sequence", c"1024", c"script"];
    ensure!(listbrowser.AllocListBrowserNodeA(&[]).is_none());
    let node = listbrowser.AllocListBrowserNodeA(&text).ok_or("AllocListBrowserNodeA failed")?;
    let mut columns = 0u32;
    let mut read = [0u32; 3];
    let mut tags = [
        t::TagItem { ti_Tag: t::LBNA_NumColumns, ti_Data: &raw mut columns as u32 },
        t::TagItem { ti_Tag: t::LBNA_Column, ti_Data: 0 },
        t::TagItem { ti_Tag: t::LBNCA_Text, ti_Data: &raw mut read[0] as u32 },
        t::TagItem { ti_Tag: t::LBNA_Column, ti_Data: 1 },
        t::TagItem { ti_Tag: t::LBNCA_Text, ti_Data: &raw mut read[1] as u32 },
        t::TagItem { ti_Tag: t::LBNA_Column, ti_Data: 2 },
        t::TagItem { ti_Tag: t::LBNCA_Text, ti_Data: &raw mut read[2] as u32 },
        t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
    ];
    // SAFETY: the node is live; each tag but the column numbers points to a writable ULONG.
    unsafe { listbrowser.GetListBrowserNodeAttrsA(node.as_raw(), tags.as_mut_ptr()) };
    ensure!(columns as u16 == 3);
    ensure!(read == text.map(|text| text.as_ptr() as u32));
    let raw = node.into_raw();
    // SAFETY: the node came from this library, is in no list, and its text is static.
    let node = unsafe { amiga_sys::listbrowser::Node::from_raw(&listbrowser, raw) };
    ensure!(node.as_raw() == raw);
    listbrowser.FreeListBrowserNode(node);
    let before = free_memory();
    for _ in 0..10_000 {
        ensure!(listbrowser.AllocListBrowserNodeA(&text).is_some());
    }
    ensure!(before.saturating_sub(free_memory()) < 32 * 1024);
    // One column, and many.
    ensure!(listbrowser.AllocListBrowserNodeA(&text[..1]).is_some());
    ensure!(listbrowser.AllocListBrowserNodeA(&[c"x"; 200]).is_some());
    Ok(())
}
