//! Checks the linked 64-bit divides (`__divdi3`, `__udivdi3`) against
//! compiler-builtins' own `__divmoddi4` and `__udivmoddi4` on edge cases and
//! random operands of every width.
//! Prints `divcheck ok N` and exits 0, or names the first mismatch (or a link
//! without amiga-link's routines) and exits 20.

use std::hint::black_box;
use std::process;

unsafe extern "C" {
    fn __divdi3(a: i64, b: i64) -> i64;
    fn __udivdi3(a: u64, b: u64) -> u64;
    fn __divmoddi4(a: i64, b: i64, rem: *mut i64) -> i64;
    fn __udivmoddi4(a: u64, b: u64, rem: *mut u64) -> u64;
}

fn signed(a: i64, b: i64) {
    let mut rem = 0;
    // SAFETY: plain C functions on integers; `b` is never zero.
    let (got, want) = unsafe { (__divdi3(black_box(a), black_box(b)), __divmoddi4(a, b, &mut rem)) };
    if got != want {
        println!("divcheck FAIL {a} / {b}: got {got}, want {want}");
        process::exit(20);
    }
}

fn unsigned(a: u64, b: u64) {
    // SAFETY: plain C functions on integers; `b` is never zero.
    let (got, want) = unsafe { (__udivdi3(black_box(a), black_box(b)), __udivmoddi4(a, b, std::ptr::null_mut())) };
    if got != want {
        println!("divcheck FAIL unsigned {a} / {b}: got {got}, want {want}");
        process::exit(20);
    }
}

/// Whether `routine` is amiga-link's int-divide.s: it holds
/// `divu.l %d2,%d0:%d1` (0x4C42 0x1400) within its first 64 words.
fn hardware(routine: *const u16) -> bool {
    // SAFETY: reads the routine's own code, which is ordinary memory.
    (0..63).any(|i| unsafe { routine.add(i).read_volatile() == 0x4C42 && routine.add(i + 1).read_volatile() == 0x1400 })
}

fn main() {
    // Otherwise compiler-builtins would be compared with itself.
    if !hardware(__divdi3 as *const u16) || !hardware(__udivdi3 as *const u16) {
        println!("divcheck FAIL: the linked divides are not amiga-link's");
        process::exit(20);
    }
    let mut count = 0u32;
    let divisors: [i64; 17] = [
        1, -1, 2, -2, 3, -7, 10, i32::MAX as i64, i32::MIN as i64, i32::MIN as i64 + 1,
        1 << 31, -(1 << 31) - 1, 1 << 32, -(1 << 32), i64::MAX, i64::MIN, 0x1_0100,
    ];
    let dividends: [i64; 14] = [
        0, 1, -1, 7, -7, i64::MIN, i64::MIN + 1, i64::MAX, i32::MAX as i64, i32::MIN as i64,
        1 << 47, -(1 << 47), 1 << 32, -(1 << 32),
    ];
    for &b in &divisors {
        for &a in &dividends {
            signed(a, b);
            unsigned(a as u64, b as u64);
            count += 2;
        }
        // Quotients either side of the 32-bit limits.
        for limit in [1i64 << 31, -(1i64 << 31), 1i64 << 32] {
            for nudge in -2..=2 {
                let a = b.wrapping_mul(limit).wrapping_add(nudge);
                signed(a, b);
                unsigned(a as u64, b as u64);
                count += 2;
            }
        }
    }
    // Random operands of random widths, so every path is taken often.
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for _ in 0..250_000 {
        let (r, s) = (next(), next());
        let a = r >> (s & 63);
        let b = (next() >> ((s >> 8) & 63)).max(1);
        unsigned(a, b);
        let (a, b) = (a as i64, b as i64);
        signed(if s & 1 << 16 != 0 { a.wrapping_neg() } else { a }, if s & 1 << 17 != 0 { b.wrapping_neg() } else { b });
        count += 2;
    }
    println!("divcheck ok {count}");
}
