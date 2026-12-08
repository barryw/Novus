// Reviewed method of the label.image handle. It replaces the method ndkgen would
// generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 label_ic.doc Autodocs.

impl Library {
    /// The label.image class (`LABEL_GetClass`), for
    /// [`Intuition::NewObjectA`](crate::Intuition::NewObjectA). It borrows
    /// the handle: the library stays open while an object of the class lives.
    pub fn LABEL_GetClass(&self) -> Option<crate::intuition::Class<'_>> {
        // SAFETY: the handle holds the open base; the vector takes no arguments.
        crate::intuition::Class::of(unsafe { LABEL_GetClass(self.as_raw()) }, crate::intuition::ClassKind::Label, self.version())
    }
}
