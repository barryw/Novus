// Reviewed methods of the layout.gadget handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 layout_gc.doc Autodocs.

impl Library {
    /// The layout.gadget class (`LAYOUT_GetClass`), for
    /// [`Intuition::NewObjectA`](crate::Intuition::NewObjectA). It borrows
    /// the handle: the library stays open while an object of the class lives.
    pub fn LAYOUT_GetClass(&self) -> Option<crate::intuition::Class<'_>> {
        // SAFETY: the handle holds the open base; the vector takes no arguments.
        crate::intuition::Class::of(unsafe { LAYOUT_GetClass(self.as_raw()) }, crate::intuition::ClassKind::Layout, self.version())
    }

    /// The page class of layout.gadget (`PAGE_GetClass`), a class of its
    /// own; see [`Library::LAYOUT_GetClass`].
    pub fn PAGE_GetClass(&self) -> Option<crate::intuition::Class<'_>> {
        // SAFETY: the handle holds the open base; the vector takes no arguments.
        crate::intuition::Class::of(unsafe { PAGE_GetClass(self.as_raw()) }, crate::intuition::ClassKind::Page, self.version())
    }
}
