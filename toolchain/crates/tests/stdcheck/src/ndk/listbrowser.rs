//! `listbrowser.gadget`: row nodes.

use super::reaction::{free_memory, load};
use crate::Check;
use amiga_sys::listbrowser::ColumnTag;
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
    // The node shows copies of the texts, which it owns.
    for (read, text) in read.into_iter().zip(text) {
        // SAFETY: the attribute is the column's NUL-terminated text.
        ensure!(read != text.as_ptr() as u32 && unsafe { std::ffi::CStr::from_ptr(read as *const _) } == text);
    }
    let raw = node.into_raw();
    // SAFETY: the node came from this library and is in no list; its text is a copy `into_raw` left alive.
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
    // The largest counts the method accepts: each node has that many
    // columns, keeps the text of the last one, and gives its memory back.
    let wide = vec![c"wide"; 32767];
    for count in [255, 256, 1000, 32767] {
        let before = free_memory();
        match listbrowser.AllocListBrowserNodeA(&wide[..count]) {
            Some(node) => {
                let (mut columns, mut last) = (0u32, 0u32);
                let mut tags = [
                    t::TagItem { ti_Tag: t::LBNA_NumColumns, ti_Data: &raw mut columns as u32 },
                    t::TagItem { ti_Tag: t::LBNA_Column, ti_Data: count as u32 - 1 },
                    t::TagItem { ti_Tag: t::LBNCA_Text, ti_Data: &raw mut last as u32 },
                    t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
                ];
                // SAFETY: as above.
                unsafe { listbrowser.GetListBrowserNodeAttrsA(node.as_raw(), tags.as_mut_ptr()) };
                let used = before.saturating_sub(free_memory());
                println!("  listbrowser: {count} columns: node of {columns:#x} columns, {used} bytes");
                // SAFETY: the attribute is the column's NUL-terminated text.
                ensure!(columns as usize == count && last != 0 && unsafe { std::ffi::CStr::from_ptr(last as *const _) } == wide[0]);
            }
            None => println!("  listbrowser: {count} columns: NULL"),
        }
        ensure!(before.saturating_sub(free_memory()) < 32 * 1024);
    }
    ensure!(listbrowser.AllocListBrowserNodeA(&[c"x"; 32768]).is_none());

    // Column information forgotten is freed, with its copies of the titles,
    // when the handle it came from is dropped.
    let columns: [&[ColumnTag<'_>]; 2] = [&[ColumnTag::LBCIA_Title(c"Name")], &[ColumnTag::LBCIA_Title(c"Size")]];
    if listbrowser.v45().is_some_and(|v45| v45.AllocLBColumnInfoA(&columns).is_some()) {
        let second = Listbrowser::open(0).map_err(|error| error.to_string())?;
        super::exit::forgotten("listbrowser column information", second, 100, |listbrowser| {
            listbrowser.v45().and_then(|v45| v45.AllocLBColumnInfoA(&columns)).map(std::mem::forget).is_some()
        })?;
    } else {
        println!("  listbrowser: no column information to forget");
    }
    Ok(())
}
