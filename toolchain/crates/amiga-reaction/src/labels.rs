//! Text storage for ReAction gadgets; NDK retains each string pointer.
extern crate alloc;

use alloc::{boxed::Box, ffi::CString, vec::Vec};
use core::ffi::CStr;

pub(crate) struct OwnedLabels {
    _strings: Vec<CString>,
    pub(crate) pointers: Box<[u32]>,
}

impl OwnedLabels {
    pub(crate) fn new(labels: &[&CStr]) -> Self {
        let strings: Vec<_> = labels.iter().map(|label| CString::from(*label)).collect();
        let pointers = strings.iter().map(|label| label.as_ptr() as u32)
            .chain(core::iter::once(0)).collect::<Vec<_>>().into_boxed_slice();
        Self { _strings: strings, pointers }
    }
}

#[cfg(test)]
mod tests {
    use super::OwnedLabels;
    use alloc::ffi::CString;

    #[test]
    fn chooser_copies_labels_and_terminates_array() {
        let source = CString::new("Network").unwrap();
        let labels = OwnedLabels::new(&[source.as_c_str()]);
        drop(source);
        assert_eq!(labels._strings[0].to_bytes(), b"Network");
        assert_eq!(labels.pointers.len(), 2);
        assert_eq!(labels.pointers[1], 0);
    }
}
