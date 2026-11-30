//! Atomic read-modify-write helpers for AmigaOS.
//!
//! Classic Amigas have one CPU, so masking interrupts makes these operations
//! atomic against other tasks and interrupt handlers without a locked bus cycle.

use core::arch::asm;

const ABS_EXEC_BASE: u32 = 4;

macro_rules! exec_call {
    ($vector:literal) => {
        asm!(
            "move.l %a6, -(%sp)",
            "move.l ({exec}), %a6",
            concat!("jsr (", $vector, ", %a6)"),
            "move.l (%sp)+, %a6",
            exec = in(reg_addr) ABS_EXEC_BASE,
            lateout("d0") _,
            lateout("d1") _,
            lateout("a0") _,
            lateout("a1") _,
        )
    };
}

#[inline(always)]
unsafe fn disable() {
    // SAFETY: exec.library is always available at address 4.
    unsafe { exec_call!("-120") };
}

#[inline(always)]
unsafe fn enable() {
    // SAFETY: paired with a preceding `disable`.
    unsafe { exec_call!("-126") };
}

macro_rules! atomic_rmw {
    ($name:ident, $ty:ty, $op:expr, $fetch:expr) => {
        intrinsics! {
            pub unsafe extern "C" fn $name(ptr: *mut $ty, val: $ty) -> $ty {
                // SAFETY: the caller guarantees `ptr` is valid and aligned.
                unsafe {
                    disable();
                    let old = ptr.read_volatile();
                    let new = $op(old, val);
                    ptr.write_volatile(new);
                    enable();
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
                    disable();
                    let current = ptr.read_volatile();
                    if current == oldval {
                        ptr.write_volatile(newval);
                    }
                    enable();
                    current
                }
            }
        }
    };
}

include!("arm_thumb_shared.rs");
