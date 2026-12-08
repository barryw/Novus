// Reviewed method of the button.gadget handle. It replaces the method ndkgen would
// generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 button_gc.doc Autodocs.

impl Library {
    /// The button.gadget class (`BUTTON_GetClass`), for
    /// [`Intuition::NewObjectA`](crate::Intuition::NewObjectA). It borrows
    /// the handle: the library stays open while an object of the class lives.
    pub fn BUTTON_GetClass(&self) -> Option<crate::intuition::Class<'_>> {
        // SAFETY: the handle holds the open base; the vector takes no arguments.
        crate::intuition::Class::of(unsafe { BUTTON_GetClass(self.as_raw()) }, crate::intuition::ClassKind::Button, self.version())
    }
}
