#![forbid(unsafe_code)]

use amiga::library::prelude::*;
use core::ptr::null_mut;

#[amiga_library(name = "mathutils.library", version = 1, revision = 0)]
mod mathutils {
    #[export]
    pub fn add(a: i32, b: i32) -> i32 {
        a + b
    }

    #[export]
    pub fn multiply(a: i32, b: i32) -> i32 {
        a * b
    }
}

#[test]
fn safe_library_definition_keeps_manifest_and_exports() {
    assert_eq!(mathutils::add(2, 3), 5);
    assert_eq!(mathutils::multiply(2, 3), 6);
    assert!(mathutils::__NOVUS_LIBRARY_MANIFEST.starts_with(b"NOVUS_LIBRARY_V2\0mathutils.library\01\00\0"));
    assert_eq!((mathutils::__NOVUS_EXPORT_mathutils_add)(null_mut(), 2, 3), 5);
    assert_eq!((mathutils::__NOVUS_EXPORT_mathutils_multiply)(null_mut(), 2, 3), 6);
}
