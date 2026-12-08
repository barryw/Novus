// Reviewed method of the integer.gadget handle. It replaces the method ndkgen would
// generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 integer_gc.doc Autodocs.

impl Library {
    /// The integer.gadget class (`INTEGER_GetClass`), for
    /// [`Intuition::NewObjectA`](crate::Intuition::NewObjectA). It borrows
    /// the handle: the library stays open while an object of the class lives.
    pub fn INTEGER_GetClass(&self) -> Option<crate::intuition::Class<'_>> {
        // SAFETY: the handle holds the open base; the vector takes no arguments.
        crate::intuition::Class::of(unsafe { INTEGER_GetClass(self.as_raw()) }, crate::intuition::ClassKind::Integer, self.version())
    }
}
