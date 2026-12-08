// Reviewed methods of the clicktab.gadget handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 clicktab_gc.doc Autodocs.

// The list's `info` is 1 while every node's number is its position in the list.
crate::intuition::node_list!("clicktab", "AllocClickTabNodeA", FreeClickTabNode, "CLICKTAB_Labels", 1, |info, count, number| Some(info & (number == count as u32) as u32));

impl Library {
    /// The clicktab.gadget class (`CLICKTAB_GetClass`), for
    /// [`Intuition::NewObjectA`](crate::Intuition::NewObjectA). It borrows
    /// the handle: the library stays open while an object of the class lives.
    pub fn CLICKTAB_GetClass(&self) -> Option<crate::intuition::Class<'_>> {
        // SAFETY: the handle holds the open base; the vector takes no arguments.
        crate::intuition::Class::of(unsafe { CLICKTAB_GetClass(self.as_raw()) }, crate::intuition::ClassKind::ClickTab, self.version())
    }

    /// Allocates a node for one tab labelled `text` with the ID `number`
    /// (`AllocClickTabNodeA` with `TNA_Text` and `TNA_Number`). The node
    /// gets a copy of the text. `None` without memory for the copy and when
    /// the vector returns NULL; the Autodoc does not say when it does, or
    /// that NULL means failure. Other attributes are set with the raw
    /// `SetClickTabNodeAttrsA`.
    ///
    /// Number the tabs 0, 1, 2, ... in the order they are added: the Autodoc
    /// does not say what `CLICKTAB_Current` does with a number no tab has,
    /// so only a list numbered that way can have a current tab other than 0.
    ///
    /// ```no_run
    /// let clicktab = amiga_sys::Clicktab::open(0)?;
    /// let mut tabs = clicktab.NewList().ok_or("no list")?;
    /// for (number, text) in [c"General", c"Colours"].into_iter().enumerate() {
    ///     tabs.AddTail(clicktab.AllocClickTabNodeA(text, number as i16).ok_or("no node")?).map_err(|_| "not added")?;
    /// }
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocClickTabNodeA(&self, text: &core::ffi::CStr, number: t::WORD) -> Option<Node<'_>> {
        let copy = core::ptr::NonNull::new(crate::intuition::Kept::new(0, core::iter::once(text.to_bytes()), true))?;
        let mut tags = [
            t::TagItem { ti_Tag: t::TNA_Text, ti_Data: crate::intuition::Kept::bytes(copy.as_ptr()) as u32 },
            t::TagItem { ti_Tag: t::TNA_Number, ti_Data: number as u32 },
            t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
        ];
        // SAFETY: the tag list ends with TAG_DONE and its one string is a
        // NUL-terminated copy that lives as long as the node.
        let node = core::ptr::NonNull::new(unsafe { AllocClickTabNodeA(self.as_raw(), tags.as_mut_ptr()) });
        if node.is_none() {
            // SAFETY: no node was made to read the copy.
            unsafe { crate::intuition::Kept::free(copy.as_ptr()) };
        }
        Some(Node { library: self, node: node?, text: copy.as_ptr(), info: number as u16 as u32 })
    }

    /// Frees a node (`FreeClickTabNode`), as dropping it does.
    pub fn FreeClickTabNode(&self, node: Node<'_>) {
        drop(node);
    }
}
