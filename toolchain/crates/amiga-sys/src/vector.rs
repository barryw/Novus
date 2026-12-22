//! Raw Amiga library vector calls. Higher SDK layers own and validate bases.

use crate::types::Library;

type Vector = unsafe extern "m68k-amiga-vector" fn(
    u32, u32, u32, u32, u32, u32, u32, u32,
    u32, u32, u32, u32, u32, u32, u32,
) -> u32;

/// Calls a six-byte library vector with fixed D0-D7/A0-A5 register slots.
///
/// `registers[0..8]` supply D0-D7; `registers[8..14]` supply A0-A5.
/// Unused slots should be zero. The compiler preserves caller A6.
///
/// # Safety
/// `base` must be an open library with a live vector at `LVO`; its register
/// contract must match `registers` and a D0 result. Caller must validate
/// library identity, version, and `lib_NegSize` before invoking this function.
#[inline(always)]
pub unsafe fn call<const LVO: i32>(base: *mut Library, registers: [u32; 14]) -> u32 {
    const { assert!(LVO < 0 && LVO >= -32768 && LVO % 6 == 0); }
    let entry: Vector = unsafe { core::mem::transmute(LVO as usize) };
    unsafe {
        entry(
            base as u32,
            registers[0], registers[1], registers[2], registers[3],
            registers[4], registers[5], registers[6], registers[7],
            registers[8], registers[9], registers[10], registers[11],
            registers[12], registers[13],
        )
    }
}
