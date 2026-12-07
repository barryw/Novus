//! Atomic read-modify-write helpers for AmigaOS.
//!
//! Classic Amigas have one CPU, so masking interrupts makes these operations
//! atomic against other tasks and interrupt handlers without a locked bus cycle.

use core::arch::asm;

/// Byte offset of `ExecBase.IDNestCnt`.
const ID_NEST: u32 = 294;

/// The `DISABLE` macro of `exec/ables.i`, inline: a library call to `Disable`
/// costs several times the operation it protects. Returns ExecBase and the
/// address of `INTENA` for `enable`.
#[inline(always)]
unsafe fn disable() -> (*mut u8, *mut u16) {
    let exec: *mut u8;
    let intena: *mut u16;
    // SAFETY: ExecBase is at address 4; writing INTENA and IDNestCnt this way is
    // the documented macro.
    unsafe {
        asm!(
            "move.l 4, {exec}",
            "lea 0xdff09a, {intena}",
            "move.w #0x4000, ({intena})",
            "add.b #1, ({nest},{exec})",
            exec = out(reg_addr) exec,
            intena = out(reg_addr) intena,
            nest = const ID_NEST,
        );
    }
    (exec, intena)
}

/// The `ENABLE` macro of `exec/ables.i`.
#[inline(always)]
unsafe fn enable((exec, intena): (*mut u8, *mut u16)) {
    // SAFETY: paired with a preceding `disable`.
    unsafe {
        asm!(
            "sub.b #1, ({nest},{exec})",
            "bge 2f",
            "move.w #0xc000, ({intena})",
            "2:",
            exec = in(reg_addr) exec,
            intena = in(reg_addr) intena,
            nest = const ID_NEST,
        );
    }
}

macro_rules! atomic_rmw {
    ($name:ident, $ty:ty, $op:expr, $fetch:expr) => {
        intrinsics! {
            pub unsafe extern "C" fn $name(ptr: *mut $ty, val: $ty) -> $ty {
                // SAFETY: the caller guarantees `ptr` is valid and aligned.
                unsafe {
                    let state = disable();
                    let old = ptr.read_volatile();
                    let new = $op(old, val);
                    ptr.write_volatile(new);
                    enable(state);
                    $fetch(old, new)
                }
            }
        }
    };

    (@old $name:ident, $ty:ty, $op:expr) => {
        atomic_rmw!($name, $ty, $op, |old: $ty, _: $ty| old);
    };

    (@new $name:ident, $ty:ty, $op:expr) => {
        atomic_rmw!($name, $ty, $op, |_: $ty, new: $ty| new);
    };
}

macro_rules! atomic_cmpxchg {
    ($name:ident, $ty:ty) => {
        intrinsics! {
            pub unsafe extern "C" fn $name(ptr: *mut $ty, oldval: $ty, newval: $ty) -> $ty {
                // SAFETY: the caller guarantees `ptr` is valid and aligned.
                unsafe {
                    let state = disable();
                    let current = ptr.read_volatile();
                    if current == oldval {
                        ptr.write_volatile(newval);
                    }
                    enable(state);
                    current
                }
            }
        }
    };
}

include!("arm_thumb_shared.rs");
