// Reviewed methods of the chooser.gadget handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 chooser_gc.doc Autodocs.

crate::intuition::node_list!("chooser", "AllocChooserNodeA", FreeChooserNode, "CHOOSER_Labels", 0, |_, _, _| Some(0));

impl Library {
    /// The chooser.gadget class (`CHOOSER_GetClass`), for
    /// [`Intuition::NewObjectA`](crate::Intuition::NewObjectA). It borrows
    /// the handle: the library stays open while an object of the class lives.
    pub fn CHOOSER_GetClass(&self) -> Option<crate::intuition::Class<'_>> {
        // SAFETY: the handle holds the open base; the vector takes no arguments.
        crate::intuition::Class::of(unsafe { CHOOSER_GetClass(self.as_raw()) }, crate::intuition::ClassKind::Chooser, self.version())
    }

    /// Allocates a node showing `text` as one line of a chooser's menu
    /// (`AllocChooserNodeA` with `CNA_Text`, the one attribute a node must
    /// have). The node gets a copy of the text. `None` without memory for
    /// the copy and when the vector returns NULL; the Autodoc does not say
    /// when it does, or that NULL means failure. Other attributes are set
    /// with the raw `SetChooserNodeAttrsA`.
    ///
    /// ```no_run
    /// let chooser = amiga_sys::Chooser::open(0)?;
    /// let mut labels = chooser.NewList().ok_or("no list")?;
    /// for text in [c"Coffee", c"Tea"] {
    ///     labels.AddTail(chooser.AllocChooserNodeA(text).ok_or("no node")?).map_err(|_| "not added")?;
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocChooserNodeA(&self, text: &core::ffi::CStr) -> Option<Node<'_>> {
        let copy = core::ptr::NonNull::new(crate::intuition::Kept::new(0, core::iter::once(text.to_bytes()), true))?;
        let mut tags = [
            t::TagItem { ti_Tag: t::CNA_Text, ti_Data: crate::intuition::Kept::bytes(copy.as_ptr()) as u32 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        // SAFETY: the tag list ends with TAG_DONE and its one string is a
        // NUL-terminated copy that lives as long as the node.
        let node = core::ptr::NonNull::new(unsafe { AllocChooserNodeA(self.as_raw(), tags.as_mut_ptr()) });
        if node.is_none() {
            // SAFETY: no node was made to read the copy.
            unsafe { crate::intuition::Kept::free(copy.as_ptr()) };
        }
        Some(Node { library: self, node: node?, text: copy.as_ptr(), info: 0 })
    }

    /// Frees a node (`FreeChooserNode`), as dropping it does.
    pub fn FreeChooserNode(&self, node: Node<'_>) {
        drop(node);
    }
}
