// Reviewed method of the checkbox.gadget handle. It replaces the method ndkgen would
// generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 checkbox_gc.doc Autodocs.

impl Library {
    /// The checkbox.gadget class (`CHECKBOX_GetClass`), for
    /// [`Intuition::NewObjectA`](crate::Intuition::NewObjectA). It borrows
    /// the handle: the library stays open while an object of the class lives.
    pub fn CHECKBOX_GetClass(&self) -> Option<crate::intuition::Class<'_>> {
        // SAFETY: the handle holds the open base; the vector takes no arguments.
        crate::intuition::Class::of(unsafe { CHECKBOX_GetClass(self.as_raw()) }, crate::intuition::ClassKind::CheckBox, self.version())
    }
}
