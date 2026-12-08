//! ReAction node lists remain live until their gadgets are disposed.

extern crate alloc;

use alloc::{boxed::Box, ffi::CString, vec::Vec};
use amiga_sys::{alib, clicktab, exec, listbrowser, radiobutton, types as t};
use core::ffi::CStr;

use super::{tag, Reaction};

#[derive(Clone, Copy)]
pub(crate) enum NodeKind { ClickTab, RadioButton, Browser }

pub(crate) struct NodeList {
    list: Box<t::List>,
    base: *mut t::Library,
    kind: NodeKind,
    _strings: Vec<CString>,
}

impl NodeList {
    pub(crate) fn new(reaction: &Reaction, labels: &[&CStr], kind: NodeKind) -> Option<Self> {
        let strings: Vec<_> = labels.iter().map(|label| CString::from(*label)).collect();
        // SAFETY: List is initialized before use and remains at its boxed address.
        let mut list = Box::new(unsafe { core::mem::zeroed::<t::List>() });
        unsafe { alib::NewList(&mut *list) };
        let base = match kind {
            NodeKind::ClickTab => reaction._clicktab.raw(),
            NodeKind::RadioButton => reaction.radio_base()?,
            NodeKind::Browser => reaction._listbrowser.raw(),
        };
        let mut data = Self { list, base, kind, _strings: strings };

        for (index, text) in data._strings.iter().enumerate() {
            let mut tags = match kind {
                NodeKind::ClickTab => [tag(t::TNA_Text, text.as_ptr() as u32), tag(t::TNA_Number, index as u32), tag(t::TAG_DONE, 0)],
                NodeKind::RadioButton => [tag(t::RBNA_Label, text.as_ptr() as u32), tag(t::TAG_DONE, 0), tag(t::TAG_DONE, 0)],
                NodeKind::Browser => [tag(t::LBNCA_Text, text.as_ptr() as u32), tag(t::LBNCA_CopyText, 1), tag(t::TAG_DONE, 0)],
            };
            // SAFETY: copied strings remain live in data; browser nodes also copy text.
            let node = unsafe { match kind {
                NodeKind::ClickTab => clicktab::AllocClickTabNodeA(base, tags.as_mut_ptr()),
                NodeKind::RadioButton => radiobutton::AllocRadioButtonNodeA(base, 1, tags.as_mut_ptr()),
                NodeKind::Browser => listbrowser::AllocListBrowserNodeA(base, 1, tags.as_mut_ptr()),
            }};
            if node.is_null() { return None; }
            // SAFETY: node is newly allocated and list is initialized.
            unsafe { exec::AddTail(amiga_sys::exec_base(), &mut *data.list, node) };
        }
        Some(data)
    }

    pub(crate) fn list(&mut self) -> *mut t::List { &mut *self.list }

}

impl Drop for NodeList {
    fn drop(&mut self) {
        loop {
            // SAFETY: list is initialized; each returned node is owned by this list.
            let node = unsafe { exec::RemHead(amiga_sys::exec_base(), &mut *self.list) };
            if node.is_null() { break; }
            // SAFETY: node came from this class library's allocator.
            unsafe { match self.kind {
                NodeKind::ClickTab => clicktab::FreeClickTabNode(self.base, node),
                NodeKind::RadioButton => radiobutton::FreeRadioButtonNode(self.base, node),
                NodeKind::Browser => listbrowser::FreeListBrowserNode(self.base, node),
            }};
        }
    }
}
