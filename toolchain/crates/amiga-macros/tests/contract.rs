// Generated library bridges use the m68k-only resident runtime.
#![cfg(target_arch = "m68k")]
#![forbid(unsafe_code)]

use amiga_macros::amiga_library;
use core::ptr::null_mut;

#[amiga_library(name = "mathutils.library", version = 1, revision = 0)]
mod mathutils {
    #[export]
    pub fn add(a: i32, b: i32) -> i32 {
        a + b
    }

    #[export(d1, a0)]
    pub fn narrow(a: i16, b: u8) -> i16 {
        a - i16::from(b)
    }

    #[export(private)]
    pub fn reset() {}
}

#[test]
fn safe_exports_bridges_and_manifest() {
    assert_eq!(mathutils::add(2, 3), 5);
    // Bridges take the base and 32-bit registers and return d0.
    assert_eq!((mathutils::__NOVUS_EXPORT_mathutils_add)(null_mut(), 2, 3), 5);
    assert_eq!((mathutils::__NOVUS_EXPORT_mathutils_narrow)(null_mut(), 0xFFFF_0001, 3), -2i32 as u32);
    assert_eq!((mathutils::__NOVUS_EXPORT_mathutils_reset)(null_mut()), 0);
    let manifest = String::from_utf8_lossy(&mathutils::__NOVUS_LIBRARY_MANIFEST);
    assert!(manifest.starts_with("NOVUS_LIBRARY_V2\0mathutils.library\01\00\0mathutils\00\03\0add\0d0,d1\0narrow\0d1,a0\0reset\0\0"));
    assert!(manifest.contains("Include_H/clib/mathutils_protos.h\0"));
    assert!(manifest.contains("WORD Narrow(WORD a, UBYTE b);"));
    assert!(manifest.contains("-42 VOID Reset()()\n"));
}
