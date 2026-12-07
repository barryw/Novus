// Reviewed methods of the listbrowser.gadget handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 listbrowser_gc.doc Autodocs.

/// A listbrowser node from [`Library::AllocListBrowserNodeA`], freed when dropped. The class keeps
/// its nodes private: this is a handle to one, and the text of its columns is
/// borrowed for as long as the node lives.
///
/// A gadget shows the nodes of an Exec list given to it with `LISTBROWSER_Labels`.
/// Linking a node into such a list is the caller's `unsafe` work through
/// [`Node::as_raw`] or [`Node::into_raw`]: while it is linked, or its list
/// is attached to a gadget, the node must not be dropped.
pub struct Node<'a> {
    library: &'a Library,
    node: core::ptr::NonNull<t::Node>,
}

impl<'a> Node<'a> {
    /// Wraps a node obtained elsewhere, which this value then owns.
    ///
    /// # Safety
    /// `node` must be a node from the raw `AllocListBrowserNodeA` of this library that
    /// nothing else frees, linked in no list when this value is dropped, and
    /// everything its attributes point to must stay valid for `'a`.
    pub unsafe fn from_raw(library: &'a Library, node: core::ptr::NonNull<t::Node>) -> Self { Self { library, node } }

    /// The node, for raw vector calls and for linking it into a list.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::Node> { self.node }

    /// Gives up the node without freeing it; free it with the raw
    /// `FreeListBrowserNode`, before the strings it was given are gone.
    pub fn into_raw(self) -> core::ptr::NonNull<t::Node> {
        let node = self.node;
        core::mem::forget(self);
        node
    }
}

impl Drop for Node<'_> {
    fn drop(&mut self) {
        // SAFETY: AllocListBrowserNodeA returned this node, nothing else frees it, and
        // only unsafe code could have linked it into a list.
        unsafe { FreeListBrowserNode(self.library.as_raw(), self.node.as_ptr()) };
    }
}

impl Library {
    /// Allocates a node for one row with a column for each string of `text`
    /// (`AllocListBrowserNodeA`, then `LBNA_Column` and `LBNCA_Text` for each
    /// column). The text is not copied. Other attributes are set with the
    /// raw `SetListBrowserNodeAttrsA`.
    ///
    /// `None` when the vector returns NULL, and, without calling it, for no
    /// columns and for more than 32767. The Autodoc states neither a limit on
    /// the column count (its synopsis makes it a `UWORD`, the prototype a
    /// `ULONG`) nor that NULL means failure. Observed with listbrowser.gadget
    /// of AmigaOS 3.2: nodes of 255, 256, 1000 and 32767 columns are
    /// allocated, set, read back and freed correctly, at about 66 bytes a
    /// column; larger counts were not tried, hence the limit.
    ///
    /// ```no_run
    /// let listbrowser = amiga_sys::Listbrowser::open(0)?;
    /// let row = listbrowser.AllocListBrowserNodeA(&[c"Startup-Sequence", c"1024"]).ok_or("no node")?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocListBrowserNodeA<'a>(&'a self, text: &[&'a core::ffi::CStr]) -> Option<Node<'a>> {
        if text.is_empty() || text.len() > t::WORD::MAX as usize {
            return None;
        }
        let mut none = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
        // SAFETY: the column count is 1 to 32767, the range exercised on
        // AmigaOS 3.2, and the tag list is empty.
        let node = core::ptr::NonNull::new(unsafe { AllocListBrowserNodeA(self.as_raw(), text.len() as u32, none.as_mut_ptr()) })?;
        let node = Node { library: self, node };
        for (column, text) in text.iter().enumerate() {
            let mut tags = [
                t::TagItem { ti_Tag: t::LBNA_Column, ti_Data: column as u32 },
                t::TagItem { ti_Tag: t::LBNCA_Text, ti_Data: text.as_ptr() as u32 },
                t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
            ];
            // SAFETY: the node is live and in no list, the column is one it
            // has, the tag list ends with TAG_DONE, and the string is
            // NUL-terminated and borrowed for the life of the node.
            unsafe { SetListBrowserNodeAttrsA(self.as_raw(), node.node.as_ptr(), tags.as_mut_ptr()) };
        }
        Some(node)
    }

    /// Frees a node (`FreeListBrowserNode`), as dropping it does.
    pub fn FreeListBrowserNode(&self, node: Node<'_>) {
        drop(node);
    }
}
