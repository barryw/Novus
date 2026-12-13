//! Exact-width 68020 memory-mapped register access.
//!
//! The current LLVM m68k backend can widen a volatile `u16` read used only
//! for a bit test to `move.l`, reading the adjacent register too.

/// Reads one 16-bit hardware register with `move.w`.
///
/// # Safety
/// `address` must be aligned and mapped as a readable 16-bit register.
#[inline(always)]
pub unsafe fn read_u16(address: *const u16) -> u16 {
    let value: u32;
    // SAFETY: caller guarantees address; assembly fixes the access width.
    unsafe {
        core::arch::asm!(
            "move.w ({address}), %d0",
            address = in(reg_addr) address as u32,
            out("d0") value,
            options(nostack),
        );
    }
    value as u16
}

/// Writes one 16-bit hardware register with `move.w`.
///
/// # Safety
/// `address` must be aligned and mapped as a writable 16-bit register.
#[inline(always)]
pub unsafe fn write_u16(address: *mut u16, value: u16) {
    // SAFETY: caller guarantees address; assembly fixes the access width.
    unsafe {
        core::arch::asm!(
            "move.w %d0, ({address})",
            address = in(reg_addr) address as u32,
            in("d0") value as u32,
            options(nostack),
        );
    }
}
