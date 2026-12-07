// Reviewed methods of the radiobutton.gadget handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 radio_gc.doc Autodocs.

/// A radiobutton node from [`Library::AllocRadioButtonNodeA`], freed when dropped. The class keeps
/// its nodes private: this is a handle to one, and its label is
/// borrowed for as long as the node lives.
///
/// A gadget shows the nodes of an Exec list given to it with `RADIOBUTTON_Labels`.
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
    /// `node` must be a node from the raw `AllocRadioButtonNodeA` of this library that
    /// nothing else frees, linked in no list when this value is dropped, and
    /// everything its attributes point to must stay valid for `'a`.
    pub unsafe fn from_raw(library: &'a Library, node: core::ptr::NonNull<t::Node>) -> Self { Self { library, node } }

    /// The node, for raw vector calls and for linking it into a list.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::Node> { self.node }

    /// Gives up the node without freeing it; free it with the raw
    /// `FreeRadioButtonNode`, before the strings it was given are gone.
    pub fn into_raw(self) -> core::ptr::NonNull<t::Node> {
        let node = self.node;
        core::mem::forget(self);
        node
    }
}

impl Drop for Node<'_> {
    fn drop(&mut self) {
        // SAFETY: AllocRadioButtonNodeA returned this node, nothing else frees it, and
        // only unsafe code could have linked it into a list.
        unsafe { FreeRadioButtonNode(self.library.as_raw(), self.node.as_ptr()) };
    }
}

impl Library {
    /// Allocates a node for one button labelled `label`
    /// (`AllocRadioButtonNodeA` with `RBNA_Label`). `None` when the vector
    /// returns NULL; the Autodoc does not say when it does, or that NULL
    /// means failure. `priority` becomes the node's `ln_Pri`: the vector's first
    /// argument, which the Autodoc calls `pri` and the prototype `columns`.
    ///
    /// ```no_run
    /// let radiobutton = amiga_sys::Radiobutton::open(0)?;
    /// let node = radiobutton.AllocRadioButtonNodeA(0, c"Stereo").ok_or("no node")?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocRadioButtonNodeA<'a>(&'a self, priority: t::BYTE, label: &'a core::ffi::CStr) -> Option<Node<'a>> {
        let mut tags = [
            t::TagItem { ti_Tag: t::RBNA_Label, ti_Data: label.as_ptr() as u32 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        // SAFETY: the tag list ends with TAG_DONE and its one string is
        // NUL-terminated and borrowed for the life of the node; the priority
        // fits ln_Pri.
        let node = core::ptr::NonNull::new(unsafe { AllocRadioButtonNodeA(self.as_raw(), priority as u8 as u32, tags.as_mut_ptr()) })?;
        Some(Node { library: self, node })
    }

    /// Frees a node (`FreeRadioButtonNode`), as dropping it does.
    pub fn FreeRadioButtonNode(&self, node: Node<'_>) {
        drop(node);
    }
}
