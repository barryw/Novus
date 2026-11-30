#![forbid(unsafe_code)]

use amiga::library::prelude::*;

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
fn safe_library_definition_keeps_metadata_and_exports() {
    assert_eq!(mathutils::add(2, 3), 5);
    assert_eq!(mathutils::multiply(2, 3), 6);
    assert_eq!(&__NOVUS_LIBRARY_NAME, b"mathutils.library\0");
    assert_eq!(__NOVUS_LIBRARY_VERSION, 1);
    assert_eq!(__NOVUS_LIBRARY_REVISION, 0);
    assert_eq!(__NOVUS_LIBRARY_ABI_VERSION, 1);
    let _: extern "C" fn(i32, i32) -> i32 = __NOVUS_EXPORT_mathutils_add;
    assert_eq!(__NOVUS_EXPORT_mathutils_add(2, 3), 5);
    assert_eq!(__NOVUS_EXPORT_mathutils_multiply(2, 3), 6);
}
