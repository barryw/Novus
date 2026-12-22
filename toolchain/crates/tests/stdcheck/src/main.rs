//! Exercises the AmigaOS `std` port on a real Kickstart.
//! Expects the arguments: `one "two words"`.

#![feature(allocator_api, allocator_ext, amigaos_ext, asm_experimental_arch, core_io_internals, dirfd, f16, f128, float_gamma, gethostname, io_error_more, portable_simd, random, set_permissions_nofollow, tcp_linger)]

mod gammaf128_reference;
mod powf128_reference;

use amiga::prelude::{CpuClass, Memory};
use amiga::sys::{dos, exec, locale, timer, types as t};
use amiga::{parse_decimal_u32, Dos, FormatError, RETURN_ERROR, RETURN_FAIL, RETURN_OK, RETURN_WARN};
use amiga_core::Library;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet, VecDeque};
use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::Write as _;
use std::future::Future;
use std::io::{BufRead, ErrorKind, IoSlice, IoSliceMut, IsTerminal, Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::Path;
use std::process;
use std::random::{Rng, SystemRng};
use std::simd::{Mask, Select, Simd, cmp::SimdPartialOrd};
use std::sync::{mpsc, Arc, Barrier, Condvar, Mutex};
use std::sync::atomic::{AtomicI32, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};

const RESULT_FILE: &str = "SYS:std-result.txt";
const SPAWN_MARKER: &str = "SYS:std-spawn-detached.txt";
const AMIGA_EPOCH_SECONDS: u64 = 252_460_800;

type Check = Result<(), String>;

macro_rules! ensure {
    ($condition:expr) => {
        if !$condition {
            return Err(format!("line {}: {}", line!(), stringify!($condition)));
        }
    };
}

// After `ensure!`, which its checks use.
mod ndk;
mod owners;

fn text<E: std::fmt::Display>(error: E) -> String {
    format!("{error}")
}

/// Bit-equal, except that two NaNs match: the FPU quiets signalling NaNs and
/// may alter payloads (accepted limitation of the `inline-fpu` feature).
fn same32(a: u32, b: u32) -> bool {
    a == b || (f32::from_bits(a).is_nan() && f32::from_bits(b).is_nan())
}

fn same64(a: u64, b: u64) -> bool {
    a == b || (f64::from_bits(a).is_nan() && f64::from_bits(b).is_nan())
}

fn fpu_arithmetic_differential() -> Check {
    unsafe extern "C" {
        fn __novus_addsf3_soft(a: f32, b: f32) -> f32;
        fn __novus_mulsf3_soft(a: f32, b: f32) -> f32;
        fn __novus_divsf3_soft(a: f32, b: f32) -> f32;
        fn __novus_sqrtf_soft(x: f32) -> f32;
    }
    fn check(a: u32, b: u32) -> Check {
        let (a, b) = (f32::from_bits(a), f32::from_bits(b));
        let actual = std::hint::black_box(a).sqrt().to_bits();
        let expected = unsafe { __novus_sqrtf_soft(a) }.to_bits();
        if !same32(actual, expected) {
            return Err(format!("f32 sqrt {:08x}: {:08x} != {:08x}", a.to_bits(), actual, expected));
        }
        let actual = (std::hint::black_box(a) + std::hint::black_box(b)).to_bits();
        // SAFETY: the symbol is the compiler-builtins implementation with the C ABI.
        let expected = unsafe { __novus_addsf3_soft(a, b) }.to_bits();
        if !same32(actual, expected) {
            return Err(format!("f32 add {:08x} + {:08x}: {:08x} != {:08x}", a.to_bits(), b.to_bits(), actual, expected));
        }
        let actual = (std::hint::black_box(a) - std::hint::black_box(b)).to_bits();
        // SAFETY: subtraction uses addition with the second operand's sign flipped.
        let expected = unsafe { __novus_addsf3_soft(a, f32::from_bits(b.to_bits() ^ 0x8000_0000)) }.to_bits();
        if !same32(actual, expected) {
            return Err(format!("f32 sub {:08x} - {:08x}: {:08x} != {:08x}", a.to_bits(), b.to_bits(), actual, expected));
        }
        let actual = (std::hint::black_box(a) * std::hint::black_box(b)).to_bits();
        // SAFETY: the symbol is the compiler-builtins implementation with the C ABI.
        let expected = unsafe { __novus_mulsf3_soft(a, b) }.to_bits();
        if !same32(actual, expected) {
            return Err(format!("f32 mul {:08x} * {:08x}: {:08x} != {:08x}", a.to_bits(), b.to_bits(), actual, expected));
        }
        let actual = (std::hint::black_box(a) / std::hint::black_box(b)).to_bits();
        // SAFETY: the symbol is the compiler-builtins implementation with the C ABI.
        let expected = unsafe { __novus_divsf3_soft(a, b) }.to_bits();
        if !same32(actual, expected) {
            return Err(format!("f32 div {:08x} / {:08x}: {:08x} != {:08x}", a.to_bits(), b.to_bits(), actual, expected));
        }
        Ok(())
    }
    let edges = [
        0, 0x8000_0000, 1, 0x007f_ffff, 0x0080_0000, 0x3380_0000,
        0x3380_0001, 0x3f80_0000, 0x3f80_0001, 0x7f7f_ffff,
        0x7f80_0000, 0xff80_0000, 0x7fc0_0001, 0x7f80_0001,
    ];
    for &a in &edges {
        for &b in &edges {
            check(a, b)?;
        }
    }
    let mut seed = 0x6804_0001u32;
    for _ in 0..4096 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let a = (seed & 0x807f_ffff) | (((seed >> 24) % 60 + 90) << 23);
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let b = (seed & 0x807f_ffff) | (((seed >> 24) % 60 + 90) << 23);
        check(a, b)?;
    }
    for _ in 0..2048 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let a = (seed & 0x807f_ffff) | (((seed >> 24) % 254 + 1) << 23);
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let b = (seed & 0x807f_ffff) | (((seed >> 24) % 254 + 1) << 23);
        check(a, b)?;
    }
    Ok(())
}

fn fpu_f64_arithmetic_differential() -> Check {
    unsafe extern "C" {
        fn __novus_adddf3_soft(a: f64, b: f64) -> f64;
        fn __novus_muldf3_soft(a: f64, b: f64) -> f64;
        fn __novus_divdf3_soft(a: f64, b: f64) -> f64;
        fn __novus_sqrt_soft(x: f64) -> f64;
    }
    fn check(a: u64, b: u64) -> Check {
        let (a, b) = (f64::from_bits(a), f64::from_bits(b));
        let actual = std::hint::black_box(a).sqrt().to_bits();
        let expected = unsafe { __novus_sqrt_soft(a) }.to_bits();
        if !same64(actual, expected) {
            return Err(format!("f64 sqrt {:016x}: {:016x} != {:016x}", a.to_bits(), actual, expected));
        }
        let operations = [
            ("add", (std::hint::black_box(a) + std::hint::black_box(b)).to_bits(), unsafe { __novus_adddf3_soft(a, b) }.to_bits()),
            ("sub", (std::hint::black_box(a) - std::hint::black_box(b)).to_bits(), unsafe { __novus_adddf3_soft(a, f64::from_bits(b.to_bits() ^ 0x8000_0000_0000_0000)) }.to_bits()),
            ("mul", (std::hint::black_box(a) * std::hint::black_box(b)).to_bits(), unsafe { __novus_muldf3_soft(a, b) }.to_bits()),
            ("div", (std::hint::black_box(a) / std::hint::black_box(b)).to_bits(), unsafe { __novus_divdf3_soft(a, b) }.to_bits()),
        ];
        for (name, actual, expected) in operations {
            if !same64(actual, expected) {
                return Err(format!("f64 {name} {:016x} {:016x}: {:016x} != {:016x}", a.to_bits(), b.to_bits(), actual, expected));
            }
        }
        Ok(())
    }
    let edges = [
        0, 0x8000_0000_0000_0000, 1, 0x000f_ffff_ffff_ffff,
        0x0010_0000_0000_0000, 0x3ca0_0000_0000_0000,
        0x3ff0_0000_0000_0000, 0x3ff0_0000_0000_0001,
        0x7fef_ffff_ffff_ffff, 0x7ff0_0000_0000_0000,
        0xfff0_0000_0000_0000, 0x7ff8_0000_0000_0001,
        0x7ff0_0000_0000_0001,
    ];
    for &a in &edges {
        for &b in &edges {
            check(a, b)?;
        }
    }
    let mut seed = 0x6804_0001u32;
    for (count, base, span) in [(2048, 900u64, 250u64), (1024, 1, 2046)] {
        for _ in 0..count {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let high = seed;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let a = ((high as u64 & 0x8000_0000) << 32)
                | ((base + ((high >> 20) as u64 % span)) << 52)
                | (((high as u64) & 0x000f_ffff) << 32)
                | seed as u64;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let high = seed;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let b = ((high as u64 & 0x8000_0000) << 32)
                | ((base + ((high >> 20) as u64 % span)) << 52)
                | (((high as u64) & 0x000f_ffff) << 32)
                | seed as u64;
            check(a, b)?;
        }
    }
    Ok(())
}

/// Sign-magnitude key: orders every non-NaN float bit pattern as the float order
/// (-0 == +0 handled by the caller).
fn key32(x: u32) -> i64 {
    if x >> 31 == 0 { x as i64 } else { -((x & 0x7fff_ffff) as i64) }
}

fn key64(x: u64) -> i128 {
    if x >> 63 == 0 { x as i128 } else { -((x & 0x7fff_ffff_ffff_ffff) as i128) }
}

fn f32_to_i32_reference(x: u32) -> i32 {
    let value = f32::from_bits(x);
    if value.is_nan() {
        return 0;
    }
    let exponent = ((x >> 23) & 0xff) as i32 - 127;
    if exponent < 0 {
        return 0;
    }
    let negative = x >> 31 != 0;
    if exponent >= 31 {
        return if negative { i32::MIN } else { i32::MAX };
    }
    let mantissa = (x & 0x7f_ffff) | 0x80_0000;
    let magnitude = if exponent >= 23 { mantissa << (exponent - 23) } else { mantissa >> (23 - exponent) } as i64;
    (if negative { -magnitude } else { magnitude }) as i32
}

/// Inline FPU operations against the library (software) implementations and
/// integer reference models. NaN results compare as "is NaN" only.
fn fpu_inline_check() -> Check {
    unsafe extern "C" {
        fn __extendsfdf2(a: f32) -> f64;
        fn __truncdfsf2(a: f64) -> f32;
        fn __floatsisf(a: i32) -> f32;
        fn __floatsidf(a: i32) -> f64;
    }
    fpu_arithmetic_differential()?;
    fpu_f64_arithmetic_differential()?;
    let e32 = [
        0u32, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000, 0x3380_0000, 0x3380_0001,
        0x3f80_0000, 0xbf80_0000, 0x3f80_0001, 0x4b80_0000, 0x4b7f_ffff, 0x4f00_0000, 0xcf00_0000,
        0x4eff_ffff, 0x7f7f_ffff, 0xff7f_ffff, 0x7f80_0000, 0xff80_0000, 0x7fc0_0000, 0x7f80_0001, 0xffc0_0001,
    ];
    let e64 = [
        0u64, 0x8000_0000_0000_0000, 1, 0x000f_ffff_ffff_ffff, 0x0010_0000_0000_0000,
        0x36a0_0000_0000_0000, 0x3380_0000_0000_0000, 0x3ff0_0000_0000_0000, 0xbff0_0000_0000_0000,
        0x3ff0_0000_0000_0001, 0x47e0_0000_0000_0000, 0x47ef_ffff_e000_0000, 0x47ef_ffff_e000_0001,
        0x47f0_0000_0000_0000, 0x3690_0000_0000_0000, 0x7fef_ffff_ffff_ffff, 0xffef_ffff_ffff_ffff,
        0x7ff0_0000_0000_0000, 0xfff0_0000_0000_0000, 0x7ff8_0000_0000_0000, 0x7ff0_0000_0000_0001,
        0x3810_0000_0000_0000, 0x380f_ffff_e000_0000, 0x380f_ffff_f000_0000, 0x3ff0_0000_1000_0000,
    ];
    let mut seed = 0x0404_0606u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed
    };
    let mut v32: Vec<u32> = e32.to_vec();
    for _ in 0..1500 {
        v32.push(next());
    }
    let mut v64: Vec<u64> = e64.to_vec();
    for _ in 0..1500 {
        let high = next() as u64;
        let low = next() as u64;
        v64.push((high << 32) | low);
    }
    // Values near the f32 range (and its rounding edges) as f64 for fptrunc.
    for _ in 0..1500 {
        let high = next() as u64;
        let low = next() as u64;
        let exponent = 0x36a + (high >> 20) % 0x120;
        v64.push((high & 0x8000_0000) << 32 | exponent << 52 | (high & 0xf_ffff) << 32 | low);
    }
    let ints: Vec<i32> = {
        let mut ints = vec![0, 1, -1, 16_777_216, 16_777_217, 16_777_219, -16_777_217, i32::MAX, i32::MIN, i32::MIN + 1, 0x7fff_ff80, 0x7fff_ffc0];
        for _ in 0..1500 {
            let value = next() as i32;
            ints.push(value >> (next() % 31));
        }
        ints
    };
    for &a in &v32 {
        let x = std::hint::black_box(f32::from_bits(a));
        let wide = (x as f64).to_bits();
        let expected = unsafe { __extendsfdf2(x) }.to_bits();
        if !same64(wide, expected) {
            return Err(format!("fpext {a:08x}: {wide:016x} != {expected:016x}"));
        }
        let got = std::hint::black_box(x) as i32;
        if got != f32_to_i32_reference(a) {
            return Err(format!("f32 as i32 {a:08x}: {got} != {}", f32_to_i32_reference(a)));
        }
        let (neg, abs) = ((-x).to_bits(), x.abs().to_bits());
        if neg != a ^ 0x8000_0000 && !x.is_nan() || abs != a & 0x7fff_ffff && !x.is_nan() {
            return Err(format!("f32 neg/abs {a:08x}: {neg:08x} {abs:08x}"));
        }
    }
    for &a in &v64 {
        let x = std::hint::black_box(f64::from_bits(a));
        let narrow = (x as f32).to_bits();
        let expected = unsafe { __truncdfsf2(x) }.to_bits();
        if !same32(narrow, expected) {
            return Err(format!("fptrunc {a:016x}: {narrow:08x} != {expected:08x}"));
        }
        let (neg, abs) = ((-x).to_bits(), x.abs().to_bits());
        if neg != a ^ 0x8000_0000_0000_0000 && !x.is_nan() || abs != a & 0x7fff_ffff_ffff_ffff && !x.is_nan() {
            return Err(format!("f64 neg/abs {a:016x}: {neg:016x} {abs:016x}"));
        }
    }
    for &i in &ints {
        let i = std::hint::black_box(i);
        let (single, expected) = ((i as f32).to_bits(), unsafe { __floatsisf(i) }.to_bits());
        if single != expected {
            return Err(format!("i32 {i} as f32: {single:08x} != {expected:08x}"));
        }
        let (double, expected) = ((i as f64).to_bits(), unsafe { __floatsidf(i) }.to_bits());
        if double != expected {
            return Err(format!("i32 {i} as f64: {double:016x} != {expected:016x}"));
        }
        let (small, expected) = ((i as i16 as f32).to_bits(), unsafe { __floatsisf(i as i16 as i32) }.to_bits());
        if small != expected {
            return Err(format!("i16 {} as f32", i as i16));
        }
    }
    // Every comparison predicate, f32 and f64, against a sign-magnitude model.
    fn predicates32(a: u32, b: u32) -> Check {
        let (x, y) = (std::hint::black_box(f32::from_bits(a)), std::hint::black_box(f32::from_bits(b)));
        let unordered = x.is_nan() || y.is_nan();
        let (kx, ky) = (key32(a), key32(b));
        let (eq, lt, gt) = (!unordered && kx == ky, !unordered && kx < ky, !unordered && kx > ky);
        let got = [x == y, x != y, x < y, x <= y, x > y, x >= y, x.is_nan(), x.partial_cmp(&y).is_some(), if x < y { x == x } else { y == y }];
        let want = [eq, !eq, lt, lt || eq, gt, gt || eq, f32::from_bits(a).is_nan(), !unordered,
            if lt { !x.is_nan() } else { !y.is_nan() }];
        for (index, (g, w)) in got.iter().zip(want.iter()).enumerate() {
            if g != w {
                return Err(format!("f32 predicate {index} {a:08x} {b:08x}: {g} != {w}"));
            }
        }
        // Select and branch forms of the same compare.
        let chosen = if x < y { 1 } else if x > y { 2 } else if x == y { 3 } else { 4 };
        let expected = if lt { 1 } else if gt { 2 } else if eq { 3 } else { 4 };
        if chosen != expected {
            return Err(format!("f32 select {a:08x} {b:08x}: {chosen} != {expected}"));
        }
        let bits = if !(x >= y) { b } else { a };
        let want_bits = if !(lt || gt || eq) || lt { b } else { a };
        if bits != want_bits {
            return Err(format!("f32 !(x>=y) select {a:08x} {b:08x}"));
        }
        Ok(())
    }
    fn predicates64(a: u64, b: u64) -> Check {
        let (x, y) = (std::hint::black_box(f64::from_bits(a)), std::hint::black_box(f64::from_bits(b)));
        let unordered = x.is_nan() || y.is_nan();
        let (kx, ky) = (key64(a), key64(b));
        let (eq, lt, gt) = (!unordered && kx == ky, !unordered && kx < ky, !unordered && kx > ky);
        let got = [x == y, x != y, x < y, x <= y, x > y, x >= y, x.is_nan()];
        let want = [eq, !eq, lt, lt || eq, gt, gt || eq, f64::from_bits(a).is_nan()];
        for (index, (g, w)) in got.iter().zip(want.iter()).enumerate() {
            if g != w {
                return Err(format!("f64 predicate {index} {a:016x} {b:016x}: {g} != {w}"));
            }
        }
        let chosen = if x < y { 1 } else if x > y { 2 } else if x == y { 3 } else { 4 };
        let expected = if lt { 1 } else if gt { 2 } else if eq { 3 } else { 4 };
        if chosen != expected {
            return Err(format!("f64 select {a:016x} {b:016x}: {chosen} != {expected}"));
        }
        Ok(())
    }
    for &a in &e32 {
        for &b in &e32 {
            predicates32(a, b)?;
        }
    }
    for &a in &e64 {
        for &b in &e64 {
            predicates64(a, b)?;
        }
    }
    for i in 0..v32.len() {
        predicates32(v32[i], v32[(i * 7 + 3) % v32.len()])?;
        predicates32(v32[i], v32[i])?;
        predicates64(v64[i], v64[(i * 5 + 1) % v64.len()])?;
        predicates64(v64[i], v64[i])?;
    }
    // libm special cases. exp(-inf) is not checked: FS-UAE FCMP sets NAN (not Z) for
    // equal infinities, unlike WinUAE/Amiberry fixes and real FPUs.
    ensure!(std::hint::black_box(-1000.0f64).exp().to_bits() == 0);
    ensure!(std::hint::black_box(f64::NAN).exp().is_nan());
    ensure!(std::hint::black_box(0.0f64).exp() == 1.0);
    // Live across calls, spilled and reloaded with several FP values in flight.
    let mut sum = 0.0f64;
    let mut single = 0.0f32;
    for i in 0..200 {
        let (a, b) = (std::hint::black_box(i as f64) + 0.5, std::hint::black_box(i as f32) * 0.25);
        let text = format!("{a}{b}");
        sum += a * 2.0 + text.len() as f64;
        single += b + 1.0;
    }
    ensure!(sum == 40000.0 + fpu_len_sum());
    ensure!(single == 5175.0);
    Ok(())
}

/// Emulator timing of a float-heavy loop (prints, never fails).
fn fpu_bench() -> Check {
    let start = Instant::now();
    let mut total = 0.0f64;
    let mut small = 0.0f32;
    for y in 0..40 {
        for x in 0..40 {
            let (cr, ci) = (x as f64 / 20.0 - 1.5, y as f64 / 20.0 - 1.0);
            let (mut zr, mut zi) = (0.0f64, 0.0f64);
            let mut n = 0;
            while n < 50 && zr * zr + zi * zi < 4.0 {
                let t = zr * zr - zi * zi + cr;
                zi = 2.0 * zr * zi + ci;
                zr = t;
                n += 1;
            }
            total += n as f64;
            small += (n as f32).sqrt() / 3.0;
        }
    }
    let elapsed = start.elapsed();
    println!("BENCH mandelbrot total={total} small={small} ms={}", elapsed.as_millis());
    Ok(())
}

fn alloc_bench() -> Check {
    fn churn() -> (u128, usize) {
        let start = Instant::now();
        let mut total = 0usize;
        for i in 0..20_000usize {
            total += vec![i as u8; 8 + i % 120].len();
        }
        (start.elapsed().as_millis(), total)
    }
    let (churn_empty_ms, _) = churn();
    let start = Instant::now();
    let mut held: Vec<Box<[u8; 24]>> = (0..10_000).map(|i| Box::new([i as u8; 24])).collect();
    // Free every other block, then refill: the allocator sees a fragmented heap.
    let mut index = 0;
    held.retain(|_| { index += 1; index % 2 == 0 });
    held.extend((0..5_000).map(|i| Box::new([i as u8; 24])));
    let held_ms = start.elapsed().as_millis();
    let (churn_full_ms, total) = churn();
    let start = Instant::now();
    let strings: Vec<String> = (0..3_000).map(|i| format!("entry {i}")).collect();
    let strings_ms = start.elapsed().as_millis();
    let start = Instant::now();
    drop(held);
    let free_ms = start.elapsed().as_millis();
    ensure!(strings.len() == 3_000);
    println!("BENCH alloc churn_empty={churn_empty_ms} held={held_ms} churn_full={churn_full_ms} strings={strings_ms} free={free_ms} ms total={total}");
    Ok(())
}

fn fpu_len_sum() -> f64 {
    let mut total = 0.0;
    for i in 0..200 {
        total += format!("{}{}", i as f64 + 0.5, i as f32 * 0.25).len() as f64;
    }
    total
}

fn arguments() -> Check {
    let values: Vec<String> = env::args().collect();
    ensure!(values.len() == 3);
    ensure!(values[0].ends_with("stdcheck"));
    ensure!(values[1] == "one" && values[2] == "two words");
    Ok(())
}

fn collections_and_sync() -> Check {
    fpu_arithmetic_differential()?;
    fpu_f64_arithmetic_differential()?;
    let left = std::hint::black_box(0xffff_ffffu64);
    let right = std::hint::black_box(0xffff_fffeu64);
    ensure!(left.wrapping_mul(right) == 0xffff_fffd_0000_0002);
    let left = std::hint::black_box(0x1234_5678_9abc_def0u64);
    let right = std::hint::black_box(0xfedc_ba98_7654_3210u64);
    ensure!(left.wrapping_mul(right) == 0x236d_88fe_5618_cf00);
    let left = std::hint::black_box(-0x1234_5678i64);
    let right = std::hint::black_box(0x1020_3040i64);
    ensure!(left.wrapping_mul(right) == -0x0125_8f60_ac4c_1e00i64);
    let signed = std::hint::black_box(-100_003i32);
    let divisor = std::hint::black_box(97i32);
    ensure!(signed / divisor == -1030 && signed % divisor == -93);
    let signed = std::hint::black_box(i32::MIN);
    let divisor = std::hint::black_box(3i32);
    ensure!(signed / divisor == -715_827_882 && signed % divisor == -2);
    let unsigned = std::hint::black_box(u32::MAX);
    let divisor = std::hint::black_box(97u32);
    ensure!(unsigned / divisor == 44_278_013 && unsigned % divisor == 34);
    let mut map = HashMap::new();
    for value in 0..200u32 {
        map.insert(value, value * value);
    }
    ensure!(map[&199] == 39_601);
    ensure!(map.remove(&199) == Some(39_601) && !map.contains_key(&199));
    map.entry(199).or_insert(39_601);
    ensure!(map.len() == 200);
    // The default hasher must spread consecutive and aligned keys over the
    // low bits a table takes its bucket from and the high bits of its tag.
    let state = std::hash::RandomState::new();
    for step in [1u32, 8, 0x1_0000] {
        let (mut buckets, mut tags) = (HashSet::new(), HashSet::new());
        for index in 0..4096u32 {
            let hash = std::hash::BuildHasher::hash_one(&state, index * step) as u32;
            buckets.insert(hash & 0xff);
            tags.insert(hash >> 25);
        }
        ensure!(buckets.len() >= 250 && tags.len() >= 126);
    }
    ensure!(
        std::hash::BuildHasher::hash_one(&state, "ab")
            != std::hash::BuildHasher::hash_one(&state, "ab\0")
    );
    // A frame over 32 KB: its stack offsets do not fit a 16-bit displacement,
    // and the registers it saves sit beyond that range.
    #[inline(never)]
    fn big_frame(seed: u32) -> u32 {
        let mut bytes = [0u8; 40_000];
        let mut words = [0u32; 8];
        for (index, word) in words.iter_mut().enumerate() {
            *word = std::hint::black_box(seed + index as u32);
        }
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = (index as u32 ^ seed) as u8;
        }
        std::hint::black_box(&mut bytes);
        std::hint::black_box(&mut words);
        words.iter().sum::<u32>() + bytes[39_999] as u32 + bytes[0] as u32
    }
    let seed = std::hint::black_box(5u32);
    let (before, after) = (std::hint::black_box(0x1234_5678u32), std::hint::black_box(0x9abc_def0u32));
    let framed = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || (before, big_frame(seed), after))
        .map_err(|error| error.to_string())?
        .join()
        .map_err(|_| "big frame thread panicked".to_string())?;
    ensure!(framed == (0x1234_5678, 8 * seed + 28 + ((39_999 ^ seed) & 0xff) + (seed & 0xff), 0x9abc_def0));
    // The default stacks, the main thread's and a spawned thread's, each hold
    // a 150 KB frame.
    #[inline(never)]
    fn deep_frame(seed: u32) -> u32 {
        let mut bytes = [0u8; 150_000];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = (index as u32 ^ seed) as u8;
        }
        std::hint::black_box(&mut bytes);
        bytes[149_999] as u32 + bytes[0] as u32
    }
    let deep = ((149_999 ^ seed) & 0xff) + (seed & 0xff);
    ensure!(deep_frame(seed) == deep);
    ensure!(std::thread::spawn(move || deep_frame(seed)).join().ok() == Some(deep));
    // A large allocation whose contents the optimizer can discard, freed in the
    // function that made it: the allocator's header read must not be taken for
    // an out-of-bounds access, which would delete the code after it.
    #[inline(always)]
    fn after_dead_table(noise: &[u8], run: impl FnOnce(&[u8]) -> u32) -> (u32, bool) {
        let sum = run(noise);
        (sum, std::hint::black_box(true))
    }
    let noise: Vec<u8> = (0..4096u32).map(|index| (index * 7) as u8).collect();
    let (sum, reached) = after_dead_table(&noise, |noise| {
        let table: Vec<u32> = (0..256u32).map(|n| n.rotate_left(7) ^ 0xedb8_8320).collect();
        let mut sum = 0u32;
        for _ in 0..2 {
            let mut crc = !0u32;
            for &byte in std::hint::black_box(noise) {
                crc = table[((crc ^ byte as u32) & 0xff) as usize] ^ crc >> 8;
            }
            sum ^= !crc;
        }
        sum
    });
    ensure!(sum == 0 && reached);
    let mut drained = map.clone();
    ensure!(drained.drain().count() == 200);
    ensure!(drained.is_empty());
    let ordered: BTreeMap<_, _> = map.iter().map(|(&key, &value)| (key, value)).collect();
    ensure!(ordered.range(198..200).map(|(&key, _)| key).collect::<Vec<_>>() == [198, 199]);
    let keys: BTreeSet<_> = ordered.keys().copied().collect();
    ensure!(keys.len() == 200 && keys.first() == Some(&0) && keys.last() == Some(&199));
    let hashed: HashSet<_> = keys.iter().copied().collect();
    ensure!(hashed.len() == 200 && hashed.contains(&199));
    let upper_keys: HashSet<_> = (100..300).collect();
    ensure!(hashed.intersection(&upper_keys).count() == 100);
    let mut mutable = ordered.clone();
    let mut upper = mutable.split_off(&100);
    ensure!(mutable.len() == 100 && upper.len() == 100);
    mutable.append(&mut upper);
    ensure!(mutable.len() == 200 && upper.is_empty());
    mutable.retain(|key, _| key % 2 == 0);
    ensure!(mutable.len() == 100 && mutable.range(198..).map(|(&key, _)| key).collect::<Vec<_>>() == [198]);
    let mut queue: VecDeque<_> = (0..8).collect();
    ensure!(queue.pop_front() == Some(0));
    queue.push_back(8);
    ensure!(queue.iter().copied().collect::<Vec<_>>() == (1..=8).collect::<Vec<_>>());
    ensure!(queue.make_contiguous() == [1, 2, 3, 4, 5, 6, 7, 8]);
    queue.rotate_left(3);
    ensure!(queue.front() == Some(&4) && queue.back() == Some(&3));
    queue.rotate_right(3);
    ensure!(queue.drain(2..6).collect::<Vec<_>>() == [3, 4, 5, 6]);
    ensure!(queue.into_iter().collect::<Vec<_>>() == [1, 2, 7, 8]);
    let mut heap: BinaryHeap<_> = [3, 1, 4, 2].into();
    ensure!((0..4).map(|_| heap.pop().unwrap()).collect::<Vec<_>>() == [4, 3, 2, 1]);
    let sorted = ordered.values().copied().collect::<BinaryHeap<_>>().into_sorted_vec();
    ensure!(sorted.len() == 200 && sorted.first() == Some(&0) && sorted.last() == Some(&39_601));
    ensure!(sorted.windows(2).all(|values| values[0] <= values[1]));
    ensure!(format!("{:.3}", std::f64::consts::PI) == "3.142");
    let half = env::args().count() as f64 / 6.0;
    ensure!(half == 0.5);
    ensure!((half.sin() - 0.479_425_538_604_203).abs() < 1e-10);
    ensure!((half.cos() - 0.877_582_561_890_373).abs() < 1e-10);
    ensure!(((half * 2.0).exp() - std::f64::consts::E).abs() < 1e-10);
    ensure!(((half * 4.0).ln() - std::f64::consts::LN_2).abs() < 1e-10);
    ensure!(((half * 6.0).hypot(4.0) - 5.0).abs() < 1e-10);
    ensure!(((half * 18.0).powf(half) - 3.0).abs() < 1e-10);
    ensure!((half.tan() - 0.546_302_489_843_790_5).abs() < 1e-10);
    ensure!((half.asin() - std::f64::consts::PI / 6.0).abs() < 1e-10);
    ensure!((half.acos() - std::f64::consts::PI / 3.0).abs() < 1e-10);
    ensure!(((half * 2.0).atan() - std::f64::consts::PI / 4.0).abs() < 1e-10);
    ensure!(((half * 2.0).atan2(half * 2.0) - std::f64::consts::PI / 4.0).abs() < 1e-10);
    ensure!((half.sinh() - 0.521_095_305_493_747_4).abs() < 1e-10);
    ensure!((half.cosh() - 1.127_625_965_206_380_7).abs() < 1e-10);
    ensure!((half.tanh() - 0.462_117_157_260_009_8).abs() < 1e-10);
    ensure!((half.asinh() - 0.481_211_825_059_603_47).abs() < 1e-10);
    ensure!(((half * 3.0).acosh() - 0.962_423_650_119_206_9).abs() < 1e-10);
    ensure!((half.atanh() - 0.549_306_144_334_054_8).abs() < 1e-10);
    let near_negative_one64 = std::hint::black_box(f64::from_bits((-1.0f64).to_bits() - 1));
    ensure!(near_negative_one64.atanh().is_finite());
    ensure!(near_negative_one64.atanh() == -(-near_negative_one64).atanh());
    ensure!((half.ln_1p() - 0.405_465_108_108_164_4).abs() < 1e-10);
    ensure!((half.exp_m1() - 0.648_721_270_700_128_2).abs() < 1e-10);
    let (sin, cos) = half.sin_cos();
    ensure!((sin - 0.479_425_538_604_203).abs() < 1e-10);
    ensure!((cos - 0.877_582_561_890_373).abs() < 1e-10);
    let negative = -(half * 7.0);
    ensure!(negative.ceil() == -3.0 && negative.floor() == -4.0);
    ensure!(negative.trunc() == -3.0 && negative.round() == -4.0);
    ensure!(negative.fract() == -half);
    ensure!(negative.div_euclid(2.0) == -2.0 && negative.rem_euclid(2.0) == half);
    ensure!((-0.0f64).is_sign_negative());
    ensure!(f64::NAN.is_nan() && f64::INFINITY.is_infinite());
    ensure!(((half * 6.0).exp2() - 8.0).abs() < 1e-10);
    ensure!(((half * 16.0).log2() - 3.0).abs() < 1e-10);
    ensure!(((half * 200.0).log10() - 2.0).abs() < 1e-10);
    ensure!(((half * 18.0).sqrt() - 3.0).abs() < 1e-10);
    ensure!(((half * 54.0).cbrt() - 3.0).abs() < 1e-10);
    ensure!(((half * 6.0).mul_add(4.0, 5.0) - 17.0).abs() < 1e-10);
    ensure!((half * 6.0).powi(3) == 27.0 && half.powi(-1) == 2.0);
    let large64 = std::hint::black_box(f64::from_bits((1023 + 96) << 52));
    // A constant exponent lets LLVM expand the power inline as 1 / x^11, which
    // overflows to zero. Hide it so the check exercises the runtime routine.
    ensure!(large64.powi(std::hint::black_box(-11)).to_bits() == 1 << 18);
    ensure!((half * 5.0).round() == 3.0 && (half * -5.0).round() == -3.0);
    ensure!((-half).ceil().to_bits() == (-0.0f64).to_bits());
    ensure!((-half).trunc().to_bits() == (-0.0f64).to_bits());
    let zero = half - half;
    let infinity = half / zero;
    ensure!(infinity.sin().is_nan() && (-half).sqrt().is_nan());
    ensure!(zero.ln() == f64::NEG_INFINITY && zero.exp() == 1.0);
    let x = half as f32;
    for (name, actual, expected) in [
        ("sin", x.sin(), half.sin()),
        ("cos", x.cos(), half.cos()),
        ("tan", x.tan(), half.tan()),
        ("asin", x.asin(), half.asin()),
        ("acos", x.acos(), half.acos()),
        ("atan", x.atan(), half.atan()),
        ("atan2", x.atan2(x), half.atan2(half)),
        ("sinh", x.sinh(), half.sinh()),
        ("cosh", x.cosh(), half.cosh()),
        ("tanh", x.tanh(), half.tanh()),
        ("asinh", x.asinh(), half.asinh()),
        ("acosh", (x * 3.0).acosh(), (half * 3.0).acosh()),
        ("atanh", x.atanh(), half.atanh()),
        ("exp", x.exp(), half.exp()),
        ("exp2", x.exp2(), half.exp2()),
        ("exp_m1", x.exp_m1(), half.exp_m1()),
        ("ln", x.ln(), half.ln()),
        ("ln_1p", x.ln_1p(), half.ln_1p()),
        ("log2", (x * 16.0).log2(), (half * 16.0).log2()),
        ("log10", (x * 200.0).log10(), (half * 200.0).log10()),
        ("sqrt", (x * 18.0).sqrt(), (half * 18.0).sqrt()),
        ("cbrt", (x * 54.0).cbrt(), (half * 54.0).cbrt()),
        ("hypot", (x * 6.0).hypot(4.0), (half * 6.0).hypot(4.0)),
        ("powf", (x * 18.0).powf(x), (half * 18.0).powf(half)),
        ("powi", (x * 6.0).powi(3), (half * 6.0).powi(3)),
        ("mul_add", (x * 6.0).mul_add(4.0, 5.0), (half * 6.0).mul_add(4.0, 5.0)),
        ("ceil", (x * -7.0).ceil(), (half * -7.0).ceil()),
        ("floor", (x * -7.0).floor(), (half * -7.0).floor()),
        ("trunc", (x * -7.0).trunc(), (half * -7.0).trunc()),
        ("round", (x * -7.0).round(), (half * -7.0).round()),
        ("fract", (x * -7.0).fract(), (half * -7.0).fract()),
        ("div_euclid", (x * -7.0).div_euclid(2.0), (half * -7.0).div_euclid(2.0)),
        ("rem_euclid", (x * -7.0).rem_euclid(2.0), (half * -7.0).rem_euclid(2.0)),
    ] {
        if !((f64::from(actual) - expected).abs() < 2e-5) {
            return Err(format!("f32::{name}: {actual} vs {expected}"));
        }
    }
    let (sin32, cos32) = x.sin_cos();
    ensure!((f64::from(sin32) - half.sin()).abs() < 2e-5);
    ensure!((f64::from(cos32) - half.cos()).abs() < 2e-5);
    ensure!((-0.0f32).is_sign_negative() && f32::NAN.is_nan() && f32::INFINITY.is_infinite());
    ensure!(x.powi(-1) == 2.0 && (x * 5.0).round() == 3.0 && (x * -5.0).round() == -3.0);
    let large32 = std::hint::black_box(f32::from_bits((127 + 32) << 23));
    ensure!(large32.powi(std::hint::black_box(-4)).to_bits() == 1 << 21);
    ensure!((-x).ceil().to_bits() == (-0.0f32).to_bits());
    ensure!((-x).trunc().to_bits() == (-0.0f32).to_bits());
    let zero32 = x - x;
    let infinity32 = x / zero32;
    ensure!(infinity32.sin().is_nan() && (-x).sqrt().is_nan());
    ensure!(zero32.ln() == f32::NEG_INFINITY && zero32.exp() == 1.0);
    let near_negative_one32 = std::hint::black_box(f32::from_bits((-1.0f32).to_bits() - 1));
    ensure!(near_negative_one32.atanh().is_finite());
    ensure!(near_negative_one32.atanh() == -(-near_negative_one32).atanh());
    let small = x as f16;
    ensure!(small.to_bits() == 0x3800);
    ensure!((small + small) as f32 == 1.0);
    ensure!((small * 6.0f16) as f32 == 3.0);
    ensure!(((small.sin() as f32) - x.sin()).abs() < 0.001);
    ensure!(((small.exp() as f32) - x.exp()).abs() < 0.002);
    ensure!(((small.ln() as f32) - x.ln()).abs() < 0.002);
    ensure!(((small.sqrt() as f32) - x.sqrt()).abs() < 0.002);
    ensure!(f16::NAN.is_nan() && f16::INFINITY.is_infinite());
    ensure!((-0.0f16).is_sign_negative());
    let large16 = std::hint::black_box(f16::from_bits((15 + 8) << 10));
    ensure!(large16.powi(std::hint::black_box(-2)).to_bits() == 1 << 8);
    let near_negative_one16 = std::hint::black_box(f16::from_bits((-1.0f16).to_bits() - 1));
    ensure!(near_negative_one16.atanh().is_finite());
    ensure!(near_negative_one16.atanh() == -(-near_negative_one16).atanh());
    let wide = half as f128;
    ensure!(wide.is_finite());
    ensure!((wide + wide) as f64 == 1.0);
    ensure!((wide * 6.0f128) as f64 == 3.0);
    ensure!(((wide.sqrt() as f64) - half.sqrt()).abs() < 1e-15);
    let one = wide + wide;
    let one_plus_2_to_minus_100 = f128::from_bits(one.to_bits() + (1u128 << 12));
    ensure!(one_plus_2_to_minus_100.sqrt().to_bits() == one.to_bits() + (1u128 << 11));
    let two_and_half = wide * 5.0f128;
    ensure!(two_and_half.ceil() as f64 == 3.0);
    ensure!(two_and_half.floor() as f64 == 2.0);
    ensure!(two_and_half.trunc() as f64 == 2.0);
    ensure!(two_and_half.round() as f64 == 3.0);
    ensure!(two_and_half.round_ties_even() as f64 == 2.0);
    ensure!(wide.mul_add(4.0f128, 1.0f128) as f64 == 3.0);
    let epsilon = f128::from_bits(((0x3fff - 57) as u128) << 112);
    ensure!((one + epsilon).mul_add(one - epsilon, -one) == -(epsilon * epsilon));
    let wide_zero = wide - wide;
    ensure!((wide / wide_zero).is_infinite());
    ensure!((wide_zero / wide_zero).is_nan());
    ensure!((-0.0f128).is_sign_negative());
    let large128 = std::hint::black_box(f128::from_bits(((0x3fff + 1024) as u128) << 112));
    ensure!(large128.powi(std::hint::black_box(-16)).to_bits() == 1u128 << 110);
    let near_negative_one128 = std::hint::black_box(f128::from_bits((-1.0f128).to_bits() - 1));
    ensure!(near_negative_one128.atanh().is_finite());
    ensure!(near_negative_one128.atanh() == -(-near_negative_one128).atanh());
    for (argument, expected) in [
        (wide, 0.549306144334054845697622618461262852_f128),
        (-near_negative_one128, 39.509389291916882636782230923116064356_f128),
        (f128::from_bits(((0x3fff - 100) as u128) << 112),
            7.8886090522101180541172856528278622967e-31_f128),
    ] {
        let actual = std::hint::black_box(argument).atanh();
        let error = actual.to_bits().abs_diff(expected.to_bits());
        if error > 16 {
            return Err(format!("f128 atanh({:032x}) = {:032x}, expected {:032x} ({error} ulp)",
                argument.to_bits(), actual.to_bits(), expected.to_bits()));
        }
        ensure!((-argument).atanh() == -actual);
    }
    ensure!((-0.0f128).atanh().to_bits() == (-0.0f128).to_bits());
    ensure!(1.0f128.atanh() == f128::INFINITY && (-1.0f128).atanh() == f128::NEG_INFINITY);
    ensure!(2.0f128.atanh().is_nan() && f128::NAN.atanh().is_nan());
    for (argument, expected_sin, expected_cos) in [
        (wide, 0.479425538604203000273287935215571388_f128,
            0.877582561890372716116281582603829652_f128),
        (1_000_000.0f128, -0.349993502171292952117652486780771469_f128,
            0.936752127533144786938532535074918776_f128),
        (f128::from_bits(((0x3fff + 100) as u128) << 112), -0.872183605418267309780719778213470559_f128,
            0.489178656974721449905789308751345885_f128),
        (f128::from_bits(((0x3fff + 1000) as u128) << 112), -0.159201703086242438240048630820839034_f128,
            0.987246077598913484239901796329468006_f128),
        (f128::from_bits(((0x3fff + 16000) as u128) << 112), 0.699245882207296475024404079288278640_f128,
            0.714881246233344453181191532977609171_f128),
        (f128::from_bits(((0x3fff + 16383) as u128) << 112), 0.389362998589420812694811585261059541_f128,
            0.921084390992190620687450952250575625_f128),
    ] {
        let sin = argument.sin();
        let cos = argument.cos();
        if (sin - expected_sin).abs() >= 1e-30_f128 {
            return Err(format!("f128 sin({:032x}) = {:032x}, expected {:032x}",
                argument.to_bits(), sin.to_bits(), expected_sin.to_bits()));
        }
        if (cos - expected_cos).abs() >= 1e-30_f128 {
            return Err(format!("f128 cos({:032x}) = {:032x}, expected {:032x}",
                argument.to_bits(), cos.to_bits(), expected_cos.to_bits()));
        }
        let tan = argument.tan();
        let expected_tan = expected_sin / expected_cos;
        if ((tan - expected_tan) / expected_tan).abs() >= 1e-30_f128 {
            return Err(format!("f128 tan({:032x}) = {:032x}, expected {:032x}",
                argument.to_bits(), tan.to_bits(), expected_tan.to_bits()));
        }
        let negative_tan = (-argument).tan();
        if ((negative_tan + tan) / tan).abs() >= 1e-30_f128 {
            return Err(format!("f128 tan odd symmetry ({:032x}) = {:032x}, expected {:032x}",
                argument.to_bits(), negative_tan.to_bits(), (-tan).to_bits()));
        }
        ensure!((-argument).sin() == -sin && (-argument).cos() == cos);
    }
    let half_pi = std::f128::consts::FRAC_PI_2;
    let near_pole = 23063235587371561727661983816373738.97752449653759987526_f128;
    ensure!(((half_pi.tan() - near_pole) / near_pole).abs() < 1e-30_f128);
    ensure!((-0.0f128).sin().to_bits() == (-0.0f128).to_bits());
    ensure!((-0.0f128).tan().to_bits() == (-0.0f128).to_bits());
    ensure!(f128::INFINITY.sin().is_nan() && f128::NAN.cos().is_nan()
        && f128::INFINITY.tan().is_nan());
    for (argument, expected_bits) in [
        (0.5f128, 0x3fffa61298e1e069bc972dfefab6df34u128),
        (-1.0f128, 0x3ffd78b56362cef37c6aeb7b1e0a4154u128),
        (100.0f128, 0x408f3494a9b171bf4acc225093322428u128),
        (-100.0f128, 0x3f6ea8c1f14e2af5caf3dd91375c74fdu128),
        (10000.0f128, 0x7859eeb3183dcd959f14dfe314dbc32fu128),
        (-10000.0f128, 0x07a408f3e53f28a859c7db563d18ed0cu128),
        (11356.0f128, 0x7ffe2f5c036bda9471f881247e0e3df7u128),
        (-11355.0f128, 0x0001259ef1570032b38931df9c2dc574u128),
        (-11400.0f128, 0x000000000000000000009b0b43706715u128),
        (-11433.0f128, 1u128),
    ] {
        let actual = argument.exp();
        let expected = f128::from_bits(expected_bits);
        let error = if expected_bits < 1u128 << 112 {
            actual.to_bits().abs_diff(expected_bits) <= 1
        } else {
            ((actual - expected) / expected).abs() < 1e-30_f128
        };
        if !error {
            return Err(format!("f128 exp({:032x}) = {:032x}, expected {:032x}",
                argument.to_bits(), actual.to_bits(), expected_bits));
        }
    }
    ensure!(0.0f128.exp() == 1.0f128 && (-0.0f128).exp() == 1.0f128);
    ensure!(f128::INFINITY.exp().is_infinite() && f128::NEG_INFINITY.exp() == 0.0f128
        && f128::NAN.exp().is_nan());
    ensure!(11357.0f128.exp().is_infinite() && (-11434.0f128).exp() == 0.0f128);
    for (argument, expected_bits) in [
        (0.1f128, 0x3ffbaec7b35a00d39af8238c09856ab2u128),
        (0.125f128, 0x3ffc10b022db7ae67ce76b441c27035cu128),
        (-0.125f128, 0xbffbe14aed893eef3c3c14ed960d0a2bu128),
        (0.25f128, 0x3ffd22d78f0fa06199d9ef0eda6eaaf9u128),
        (-0.25f128, 0xbffcc5041854df7d45e5f51a1b14e4b8u128),
        (1.0f128, 0x3fffb7e151628aed2a6abf7158809cf5u128),
        (-1.0f128, 0xbffe43a54e4e988641ca8a4270fadf56u128),
        (100.0f128, 0x408f3494a9b171bf4acc225093322428u128),
        (-100.0f128, 0xbfff0000000000000000000000000000u128),
        (f128::from_bits(((0x3fff - 100) as u128) << 112),
            0x3f9b0000000000000000000000000800u128),
        (-f128::from_bits(((0x3fff - 100) as u128) << 112),
            0xbf9afffffffffffffffffffffffff000u128),
    ] {
        let actual = argument.exp_m1();
        let error = actual.to_bits().abs_diff(expected_bits);
        if error > 4 || (argument.abs() < 1e-20_f128 && error > 1) {
            return Err(format!("f128 exp_m1({:032x}) = {:032x}, expected {:032x} ({error} ulp)",
                argument.to_bits(), actual.to_bits(), expected_bits));
        }
    }
    ensure!((-0.0f128).exp_m1().to_bits() == (-0.0f128).to_bits());
    ensure!(f128::INFINITY.exp_m1().is_infinite()
        && f128::NEG_INFINITY.exp_m1() == -1.0f128 && f128::NAN.exp_m1().is_nan());
    for (argument, expected_bits) in [
        (-100.25f128, 0x3f9aae89f995ad3ad5e8734d1773205au128),
        (-3.75f128, 0x3ffb306fe0a31b7152de8d5a46305c86u128),
        (-0.75f128, 0x3ffe306fe0a31b7152de8d5a46305c86u128),
        (-0.5f128, 0x3ffe6a09e667f3bcc908b2fb1366ea95u128),
        (0.25f128, 0x3fff306fe0a31b7152de8d5a46305c86u128),
        (0.5f128, 0x3fff6a09e667f3bcc908b2fb1366ea95u128),
        (10.5f128, 0x40096a09e667f3bcc908b2fb1366ea95u128),
        (100.25f128, 0x4063306fe0a31b7152de8d5a46305c86u128),
        (16383.5f128, 0x7ffe6a09e667f3bcc908b2fb1366ea95u128),
        (-16494.5f128, 1u128),
    ] {
        let actual = std::hint::black_box(argument).exp2();
        let error = actual.to_bits().abs_diff(expected_bits);
        if error > 4 {
            return Err(format!("f128 exp2({:032x}) = {:032x}, expected {:032x} ({error} ulp)",
                argument.to_bits(), actual.to_bits(), expected_bits));
        }
    }
    ensure!(f128::from_bits(1).log2().exp2() == f128::from_bits(1));
    ensure!(16384.0f128.exp2() == f128::INFINITY && (-16495.0f128).exp2() == 0.0);
    ensure!(f128::INFINITY.exp2() == f128::INFINITY
        && f128::NEG_INFINITY.exp2() == 0.0 && f128::NAN.exp2().is_nan());
    let one = 1.0f128;
    let near_one = f128::from_bits(one.to_bits() + (1u128 << 12));
    let below_one = one - f128::from_bits(((0x3fff - 100) as u128) << 112);
    for (argument, expected_bits) in [
        (0.5f128, 0xbffe62e42fefa39ef35793c7673007e6u128),
        (2.0f128, 0x3ffe62e42fefa39ef35793c7673007e6u128),
        (10.0f128, 0x400026bb1bbb5551582dd4adac5705a6u128),
        (0.75f128, 0xbffd269621134db92783beb7676c0aaau128),
        (1.5f128, 0x3ffd9f323ecbf984bf2b68d766f40522u128),
        (f128::from_bits(((0x3fff + 100) as u128) << 112),
            0x40051542457337d42e1c6b73c89d862cu128),
        (f128::from_bits(((0x3fff + 16383) as u128) << 112),
            0x400c62dea45ee3e064dbc66918126b26u128),
        (f128::from_bits(1u128 << 112), 0xc00c62d918ce2421d65ff90ac8f4ce66u128),
        (f128::from_bits(1), 0xc00c6546282207802c89d24d65e96274u128),
        (near_one, 0x3f9afffffffffffffffffffffffff000u128),
        (below_one, 0xbf9b0000000000000000000000000800u128),
    ] {
        let actual = argument.ln();
        let error = actual.to_bits().abs_diff(expected_bits);
        if error > 4 || ((argument == near_one || argument == below_one) && error > 1) {
            return Err(format!("f128 ln({:032x}) = {:032x}, expected {:032x} ({error} ulp)",
                argument.to_bits(), actual.to_bits(), expected_bits));
        }
    }
    ensure!(1.0f128.ln() == 0.0f128);
    ensure!(0.0f128.ln() == f128::NEG_INFINITY && (-0.0f128).ln() == f128::NEG_INFINITY);
    ensure!((-1.0f128).ln().is_nan() && f128::NEG_INFINITY.ln().is_nan());
    ensure!(f128::INFINITY.ln() == f128::INFINITY && f128::NAN.ln().is_nan());
    let tiny_log = f128::from_bits(((0x3fff - 100) as u128) << 112);
    for (argument, expected_bits) in [
        (0.1f128, 0x3ffb8663f793c46c69be23ca0e6f259du128),
        (-0.1f128, 0xbffbaf8e8210a415d6e61283e0400d53u128),
        (0.25f128, 0x3ffcc8ff7c79a9a21ac25d81ef2ffb9au128),
        (-0.25f128, 0xbffd269621134db92783beb7676c0aaau128),
        (1.0f128, 0x3ffe62e42fefa39ef35793c7673007e6u128),
        (-0.5f128, 0xbffe62e42fefa39ef35793c7673007e6u128),
        (f128::from_bits(((0x3fff + 100) as u128) << 112),
            0x40051542457337d42e1c6b73c89d866cu128),
        (-1.0f128 + tiny_log, 0xc0051542457337d42e1c6b73c89d862cu128),
        (tiny_log, 0x3f9afffffffffffffffffffffffff000u128),
        (-tiny_log, 0xbf9b0000000000000000000000000800u128),
    ] {
        let actual = argument.ln_1p();
        let error = actual.to_bits().abs_diff(expected_bits);
        if error > 4 || (argument.abs() == tiny_log && error > 1) {
            return Err(format!("f128 ln_1p({:032x}) = {:032x}, expected {:032x} ({error} ulp)",
                argument.to_bits(), actual.to_bits(), expected_bits));
        }
    }
    ensure!((-0.0f128).ln_1p().to_bits() == (-0.0f128).to_bits());
    ensure!((-1.0f128).ln_1p() == f128::NEG_INFINITY && (-2.0f128).ln_1p().is_nan());
    ensure!(f128::INFINITY.ln_1p() == f128::INFINITY && f128::NAN.ln_1p().is_nan());
    for (argument, expected_log2, expected_log10) in [
        (0.5f128, 0xbfff0000000000000000000000000000u128,
            0xbffd34413509f79fef311f12b35816f9u128),
        (2.0f128, 0x3fff0000000000000000000000000000u128,
            0x3ffd34413509f79fef311f12b35816f9u128),
        (10.0f128, 0x4000a934f0979a3715fc9257edfe9b60u128,
            0x3fff0000000000000000000000000000u128),
        (0.75f128, 0xbffda8ff971810a5e1817fd3b7d7e5d1u128,
            0xbffbffbfc2bbc780375837c4b0b84f39u128),
        (1.5f128, 0x3ffe2b803473f7ad0f3f401624140d17u128,
            0x3ffc68a288b60b7fc2b622430e540656u128),
        (f128::from_bits(((0x3fff + 100) as u128) << 112),
            0x40059000000000000000000000000000u128,
            0x4003e1a5e2df92e9e5bcc08d3839a3e5u128),
        (f128::from_bits(((0x3fff + 16383) as u128) << 112),
            0x400cfff8000000000000000000000000u128,
            0x400b343c6405237810b1624e370d4999u128),
        (f128::from_bits(1), 0xc00d01b8000000000000000000000000u128,
            0xc00b3653051d20c18a143b801b7c5661u128),
        (near_one, 0x3f9b71547652b82fe1777d0ffda0c6b0u128,
            0x3f99bcb7b1526e50e32a6ab7555f4c82u128),
        (1000.0f128, 0x40023ee7b471b3a9507d6dc1f27ef488u128,
            0x40008000000000000000000000000000u128),
    ] {
        for (actual, expected_bits, name) in [
            (argument.log2(), expected_log2, "log2"),
            (argument.log10(), expected_log10, "log10"),
        ] {
            let error = actual.to_bits().abs_diff(expected_bits);
            if error > 4 {
                return Err(format!("f128 {name}({:032x}) = {:032x}, expected {:032x} ({error} ulp)",
                    argument.to_bits(), actual.to_bits(), expected_bits));
            }
        }
    }
    ensure!(f128::from_bits(1).log2() == -16494.0f128);
    ensure!(10.0f128.log10() == 1.0f128);
    ensure!(0.0f128.log2() == f128::NEG_INFINITY && (-1.0f128).log10().is_nan());
    let tiny_hyperbolic = f128::from_bits(((0x3fff - 100) as u128) << 112);
    let huge_hyperbolic = f128::from_bits(((0x3fff + 1000) as u128) << 112);
    for (name, method, argument, expected_bits) in [
        ("sinh", f128::sinh as fn(f128) -> f128, wide, 0x3ffe0acd00fe63b96ca357895761ae66u128),
        ("sinh", f128::sinh, wide * 4.0, 0x4000d03cf63b6e19f6f34c802c962009u128),
        ("sinh", f128::sinh, wide * 120.0, 0x405479dbc9dc53c664932bca99420625u128),
        ("sinh", f128::sinh, wide * 22714.0, 0x7ffe9c4ee6ccd99198cfae8ca4db64a7u128),
        ("sinh", f128::sinh, tiny_hyperbolic, 0x3f9b0000000000000000000000000000u128),
        ("cosh", f128::cosh, wide, 0x3fff20ac1862ae8d0645823a4f060801u128),
        ("cosh", f128::cosh, wide * 4.0, 0x4000e18fa0df2d9bc29327f717774d0cu128),
        ("cosh", f128::cosh, wide * 120.0, 0x405479dbc9dc53c664932bca99420625u128),
        ("cosh", f128::cosh, wide * 22714.0, 0x7ffe9c4ee6ccd99198cfae8ca4db64a7u128),
        ("tanh", f128::tanh, wide, 0x3ffdd9353d7568af365128ee21c65b09u128),
        ("tanh", f128::tanh, wide * 4.0, 0x3ffeed9505e1bc3d3d33c432fc3e8256u128),
        ("tanh", f128::tanh, wide * 120.0, 0x3fff0000000000000000000000000000u128),
        ("tanh", f128::tanh, tiny_hyperbolic, 0x3f9b0000000000000000000000000000u128),
        ("asinh", f128::asinh, wide, 0x3ffdecc2caec5160994be04204a968c7u128),
        ("asinh", f128::asinh, wide * 4.0, 0x3fff719218313d0872f8e831837f0e95u128),
        ("asinh", f128::asinh, huge_hyperbolic, 0x40085aeb8fdc01b221605c35ac9eb3b9u128),
        ("asinh", f128::asinh, tiny_hyperbolic, 0x3f9b0000000000000000000000000000u128),
        ("acosh", f128::acosh, one_plus_2_to_minus_100, 0x3fcd6a09e667f3bcc908b2fb1366e8b3u128),
        ("acosh", f128::acosh, wide * 3.0, 0x3ffeecc2caec5160994be04204a968c7u128),
        ("acosh", f128::acosh, wide * 4.0, 0x3fff51242719804349be684bd0188d53u128),
        ("acosh", f128::acosh, huge_hyperbolic, 0x40085aeb8fdc01b221605c35ac9eb3b9u128),
    ] {
        let actual = method(std::hint::black_box(argument));
        let error = actual.to_bits().abs_diff(expected_bits);
        if error > 16 {
            return Err(format!("f128 {name}({:032x}) = {:032x}, expected {:032x} ({error} ulp)",
                argument.to_bits(), actual.to_bits(), expected_bits));
        }
    }
    ensure!((-0.0f128).sinh().to_bits() == (-0.0f128).to_bits());
    ensure!((-0.0f128).tanh().to_bits() == (-0.0f128).to_bits());
    ensure!((-0.0f128).asinh().to_bits() == (-0.0f128).to_bits());
    ensure!(f128::INFINITY.sinh() == f128::INFINITY && f128::NEG_INFINITY.sinh() == f128::NEG_INFINITY);
    ensure!(f128::INFINITY.cosh() == f128::INFINITY && f128::NEG_INFINITY.cosh() == f128::INFINITY);
    ensure!(f128::INFINITY.tanh() == 1.0 && f128::NEG_INFINITY.tanh() == -1.0);
    ensure!(f128::INFINITY.asinh() == f128::INFINITY && f128::NEG_INFINITY.asinh() == f128::NEG_INFINITY);
    ensure!(f128::INFINITY.acosh() == f128::INFINITY && 1.0f128.acosh() == 0.0);
    ensure!(0.5f128.acosh().is_nan() && f128::NEG_INFINITY.acosh().is_nan());
    ensure!(f128::NAN.sinh().is_nan() && f128::NAN.cosh().is_nan()
        && f128::NAN.tanh().is_nan() && f128::NAN.asinh().is_nan() && f128::NAN.acosh().is_nan());
    ensure!((wide * 22716.0f128).sinh().is_infinite() && (wide * 22716.0f128).cosh().is_infinite());
    for (argument, expected_bits) in [
        (wide, 0x3ffe965fea53d6e3c82b05999ab43dc5u128),
        (wide * 4.0, 0x3fff428a2f98d728ae223ddab715be25u128),
        (wide * 16.0, 0x40000000000000000000000000000000u128),
        (wide * 20.0, 0x400013c484138704eca8a22d724dea09u128),
        (f128::from_bits(((0x3fff + 1000) as u128) << 112), 0x414c428a2f98d728ae223ddab715be25u128),
        (f128::from_bits(((0x3fff - 1000) as u128) << 112), 0x3eb1965fea53d6e3c82b05999ab43dc5u128),
        (f128::from_bits(1), 0x2a850000000000000000000000000000u128),
        (f128::from_bits(((0x3fff + 16383) as u128) << 112), 0x55540000000000000000000000000000u128),
    ] {
        let actual = std::hint::black_box(argument).cbrt();
        let error = actual.to_bits().abs_diff(expected_bits);
        if error > 16 {
            return Err(format!("f128 cbrt({:032x}) = {:032x}, expected {:032x} ({error} ulp)",
                argument.to_bits(), actual.to_bits(), expected_bits));
        }
        ensure!((-argument).cbrt() == -actual);
    }
    let min_subnormal = f128::from_bits(1);
    let power_1000 = f128::from_bits(((0x3fff + 1000) as u128) << 112);
    let power_16383 = f128::from_bits(((0x3fff + 16383) as u128) << 112);
    for (x, y, expected_bits) in [
        (wide * 6.0, wide * 8.0, 0x40014000000000000000000000000000u128),
        (wide, wide * 1.5, 0x3ffecd82b446159f360fedeccf37f9e5u128),
        (power_1000, power_1000 * 0.5, 0x43e71e3779b97f4a7c15f39cc0605ceeu128),
        (min_subnormal, min_subnormal, 1u128),
        (one, f128::from_bits(((0x3fff - 50) as u128) << 112), 0x3fff0000000000000000000000000800u128),
        (power_16383, power_16383 * 0.5, 0x7ffe1e3779b97f4a7c15f39cc0605ceeu128),
    ] {
        let actual = std::hint::black_box(x).hypot(std::hint::black_box(y));
        let error = actual.to_bits().abs_diff(expected_bits);
        if error > 16 {
            return Err(format!("f128 hypot({:032x}, {:032x}) = {:032x}, expected {:032x} ({error} ulp)",
                x.to_bits(), y.to_bits(), actual.to_bits(), expected_bits));
        }
        ensure!(x.hypot(y) == y.hypot(x));
    }
    ensure!((-0.0f128).cbrt().to_bits() == (-0.0f128).to_bits());
    ensure!(std::hint::black_box(8.0f128).cbrt() == 2.0);
    ensure!((-0.0f128).hypot(-0.0).to_bits() == 0.0f128.to_bits());
    ensure!(f128::NEG_INFINITY.cbrt() == f128::NEG_INFINITY && f128::NAN.cbrt().is_nan());
    ensure!(f128::INFINITY.hypot(f128::NAN) == f128::INFINITY);
    ensure!(f128::NAN.hypot(f128::INFINITY) == f128::INFINITY);
    let power_100 = f128::from_bits(((0x3fff + 100) as u128) << 112);
    for (base, exponent, expected_bits) in [
        (one + wide, 3.25, 0x4000de162ab790f2a87f2046868dfddfu128),
        (one - f128::from_bits(((0x3fff - 10) as u128) << 112), 10000.0,
            0x3ff0df23548c687fc3fcda58ddf965a4u128),
        (power_1000, wide, 0x41f30000000000000000000000000000u128),
        (f128::from_bits(((0x3fff - 1000) as u128) << 112), -wide,
            0x41f30000000000000000000000000000u128),
        (one_plus_2_to_minus_100, power_100, 0x40005bf0a8b1457695355fb8ac40439bu128),
        (f128::from_bits(one.to_bits() - (1u128 << 13)), power_100,
            0x3ffd78b56362cef37c6aeb7b1e0a358eu128),
        (min_subnormal, wide, 0x1fc80000000000000000000000000000u128),
        (power_16383, -wide, 0x1fff6a09e667f3bcc908b2fb1366ea95u128),
        (one + wide * wide, -2.75, 0x3ffe152efbfc1dcc7cfe75a2da824491u128),
        (3.0, wide, 0x3fffbb67ae8584caa73b25742d7078b8u128),
        (2.0, 11.5, 0x400a6a09e667f3bcc908b2fb1366ea95u128),
    ] {
        let actual = std::hint::black_box(base).powf(std::hint::black_box(exponent));
        let error = actual.to_bits().abs_diff(expected_bits);
        if error > 16 {
            return Err(format!("f128 powf({:032x}, {:032x}) = {:032x}, expected {:032x} ({error} ulp)",
                base.to_bits(), exponent.to_bits(), actual.to_bits(), expected_bits));
        }
    }
    for (case_index, &(base_bits, exponent_bits, expected_bits)) in
        powf128_reference::CASES.iter().enumerate()
    {
        let base = f128::from_bits(base_bits);
        let exponent = f128::from_bits(exponent_bits);
        let actual_bits = std::hint::black_box(base).powf(std::hint::black_box(exponent)).to_bits();
        let error = actual_bits.abs_diff(expected_bits);
        let expected_magnitude = expected_bits & !(1u128 << 127);
        let exact_class = expected_magnitude == 0 || expected_magnitude == f128::INFINITY.to_bits();
        if (exact_class && error != 0) || (!exact_class && error > 16) {
            return Err(format!("f128 powf case {case_index}: ({base_bits:032x}, {exponent_bits:032x}) = {actual_bits:032x}, expected {expected_bits:032x} ({error} ulp)"));
        }
    }
    ensure!(one.powf(f128::NAN) == one && f128::NAN.powf(0.0) == one);
    ensure!((-one).powf(f128::INFINITY) == one);
    ensure!((-3.0f128).powf(3.0) == -27.0 && (-3.0f128).powf(4.0) == 81.0);
    ensure!((-3.0f128).powf(wide).is_nan());
    ensure!((-0.0f128).powf(3.0).to_bits() == (-0.0f128).to_bits());
    ensure!((-0.0f128).powf(-3.0) == f128::NEG_INFINITY);
    ensure!(f128::NEG_INFINITY.powf(3.0) == f128::NEG_INFINITY);
    ensure!(f128::NEG_INFINITY.powf(2.0) == f128::INFINITY);
    ensure!(f128::INFINITY.powf(-wide) == 0.0 && power_16383.powf(2.0) == f128::INFINITY);
    for (argument_bits, expected_bits) in [
        (0x3f9b0000000000000000000000000000u128, 0x3f9b0000000000000000000000000000u128),
        (0x3ffc0000000000000000000000000000u128, 0x3ffbfd5ba9aac2f6dc65912f313e7d11u128),
        (0x3ffe0000000000000000000000000000u128, 0x3ffddac670561bb4f68adfc88bd97875u128),
        (0x3fff0000000000000000000000000000u128, 0x3ffe921fb54442d18469898cc51701b8u128),
        (0x3fff8000000000000000000000000000u128, 0x3ffef730bd281f69b200f10f5e197794u128),
        (0x40024000000000000000000000000000u128, 0x3fff789bd2c16005382eabf0cd4b6aaeu128),
        (0x3ffdbfffffffffffffffffffffffffffu128, 0x3ffda64eec3cc23fcb6c84f92bd2003cu128),
        (0x3ffdc000000000000000000000000000u128, 0x3ffda64eec3cc23fcb6c84f92bd2003du128),
        (0x3ffdc000000000000000000000000001u128, 0x3ffda64eec3cc23fcb6c84f92bd2003eu128),
        (0x3ffe5fffffffffffffffffffffffffffu128, 0x3ffe345f01cce37bb440844df1c4409fu128),
        (0x3ffe6000000000000000000000000000u128, 0x3ffe345f01cce37bb440844df1c440a0u128),
        (0x3ffe6000000000000000000000000001u128, 0x3ffe345f01cce37bb440844df1c440a1u128),
        (0x3fff2fffffffffffffffffffffffffffu128, 0x3ffebde70ed439fe6cba95391a7f421au128),
        (0x3fff3000000000000000000000000000u128, 0x3ffebde70ed439fe6cba95391a7f421bu128),
        (0x3fff3000000000000000000000000001u128, 0x3ffebde70ed439fe6cba95391a7f421cu128),
        (0x400037ffffffffffffffffffffffffffu128, 0x3fff2e75728833a54116e3ef7326bd98u128),
        (0x40003800000000000000000000000000u128, 0x3fff2e75728833a54116e3ef7326bd98u128),
        (0x40003800000000000000000000000001u128, 0x3fff2e75728833a54116e3ef7326bd99u128),
        (0x40630000000000000000000000000000u128, 0x3fff921fb54442d18469898cc516f1b8u128),
        (0x43e70000000000000000000000000000u128, 0x3fff921fb54442d18469898cc51701b8u128),
        (0x7ffe0000000000000000000000000000u128, 0x3fff921fb54442d18469898cc51701b8u128),
    ] {
        let argument = f128::from_bits(argument_bits);
        let actual = std::hint::black_box(argument).atan();
        let error = actual.to_bits().abs_diff(expected_bits);
        if error > 16 {
            return Err(format!("f128 atan({argument_bits:032x}) = {:032x}, expected {expected_bits:032x} ({error} ulp)",
                actual.to_bits()));
        }
        ensure!((-argument).atan() == -actual);
    }
    ensure!((-0.0f128).atan().to_bits() == (-0.0f128).to_bits());
    ensure!(f128::INFINITY.atan().to_bits() == 0x3fff921fb54442d18469898cc51701b8u128);
    ensure!(f128::NAN.atan().is_nan());
    // Binary128 reference results rounded from mpmath at 300 decimal digits.
    for (y_bits, x_bits, expected_bits) in [
        (0x3fff0000000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0x3ffe921fb54442d18469898cc51701b8u128),
        (0x3fff0000000000000000000000000000u128, 0xbfff0000000000000000000000000000u128, 0x40002d97c7f3321d234f272993d1414au128),
        (0xbfff0000000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0xbffe921fb54442d18469898cc51701b8u128),
        (0xbfff0000000000000000000000000000u128, 0xbfff0000000000000000000000000000u128, 0xc0002d97c7f3321d234f272993d1414au128),
        (0x40008000000000000000000000000000u128, 0x40010000000000000000000000000000u128, 0x3ffe4978fa3269ee12483350fe548afbu128),
        (0x40008000000000000000000000000000u128, 0xc0010000000000000000000000000000u128, 0x40003fc176b7a855ffd77cb88581def9u128),
        (0xc0008000000000000000000000000000u128, 0x40010000000000000000000000000000u128, 0xbffe4978fa3269ee12483350fe548afbu128),
        (0xc0008000000000000000000000000000u128, 0xc0010000000000000000000000000000u128, 0xc0003fc176b7a855ffd77cb88581def9u128),
        (0x4001c000000000000000000000000000u128, 0x40008000000000000000000000000000u128, 0x3fff2a78b84fbf5fc114fb2718b61c56u128),
        (0x4001c000000000000000000000000000u128, 0xc0008000000000000000000000000000u128, 0x3ffff9c6b238c64347be17f27177e71au128),
        (0x3f9b0000000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0x3f9b0000000000000000000000000000u128),
        (0xbf9b0000000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0xbf9b0000000000000000000000000000u128),
        (0x3f9b0000000000000000000000000000u128, 0xbfff0000000000000000000000000000u128, 0x4000921fb54442d18469898cc516f9b8u128),
        (0xbf9b0000000000000000000000000000u128, 0xbfff0000000000000000000000000000u128, 0xc000921fb54442d18469898cc516f9b8u128),
        (0x3fff0000000000000000000000000000u128, 0x3f9b0000000000000000000000000000u128, 0x3fff921fb54442d18469898cc516f1b8u128),
        (0xbfff0000000000000000000000000000u128, 0x3f9b0000000000000000000000000000u128, 0xbfff921fb54442d18469898cc516f1b8u128),
        (0x3fff0000000000000000000000000000u128, 0xbf9b0000000000000000000000000000u128, 0x3fff921fb54442d18469898cc51711b8u128),
        (0xbfff0000000000000000000000000000u128, 0xbf9b0000000000000000000000000000u128, 0xbfff921fb54442d18469898cc51711b8u128),
        (0x40630000000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0x3fff921fb54442d18469898cc516f1b8u128),
        (0x40630000000000000000000000000000u128, 0xbfff0000000000000000000000000000u128, 0x3fff921fb54442d18469898cc51711b8u128),
        (0x3fff0000000000000000000000000000u128, 0x40630000000000000000000000000000u128, 0x3f9b0000000000000000000000000000u128),
        (0x3fff0000000000000000000000000000u128, 0xc0630000000000000000000000000000u128, 0x4000921fb54442d18469898cc516f9b8u128),
        (0x3ffdbfffffffffffffffffffffffffffu128, 0x3fff0000000000000000000000000000u128, 0x3ffda64eec3cc23fcb6c84f92bd2003cu128),
        (0x3ffdc000000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0x3ffda64eec3cc23fcb6c84f92bd2003du128),
        (0x3ffdc000000000000000000000000001u128, 0x3fff0000000000000000000000000000u128, 0x3ffda64eec3cc23fcb6c84f92bd2003eu128),
    ] {
        let y = f128::from_bits(y_bits);
        let x = f128::from_bits(x_bits);
        let actual_bits = std::hint::black_box(y).atan2(std::hint::black_box(x)).to_bits();
        let error = actual_bits.abs_diff(expected_bits);
        if error > 16 {
            return Err(format!("f128 atan2({y_bits:032x}, {x_bits:032x}) = {actual_bits:032x}, expected {expected_bits:032x} ({error} ulp)"));
        }
    }
    let positive_zero = 0.0f128;
    let negative_zero = -positive_zero;
    let pi = std::f128::consts::PI;
    let half_pi = std::f128::consts::FRAC_PI_2;
    ensure!(positive_zero.atan2(1.0).to_bits() == positive_zero.to_bits());
    ensure!(negative_zero.atan2(1.0).to_bits() == negative_zero.to_bits());
    ensure!(positive_zero.atan2(-1.0).to_bits() == pi.to_bits());
    ensure!(negative_zero.atan2(-1.0).to_bits() == (-pi).to_bits());
    ensure!(positive_zero.atan2(negative_zero).to_bits() == pi.to_bits());
    ensure!(negative_zero.atan2(negative_zero).to_bits() == (-pi).to_bits());
    ensure!(1.0f128.atan2(positive_zero).to_bits() == half_pi.to_bits());
    ensure!((-1.0f128).atan2(negative_zero).to_bits() == (-half_pi).to_bits());
    ensure!(1.0f128.atan2(f128::INFINITY).to_bits() == positive_zero.to_bits());
    ensure!((-1.0f128).atan2(f128::INFINITY).to_bits() == negative_zero.to_bits());
    ensure!(1.0f128.atan2(f128::NEG_INFINITY).to_bits() == pi.to_bits());
    ensure!(f128::INFINITY.atan2(1.0).to_bits() == half_pi.to_bits());
    ensure!(f128::INFINITY.atan2(f128::INFINITY).to_bits() == std::f128::consts::FRAC_PI_4.to_bits());
    ensure!(f128::NEG_INFINITY.atan2(f128::INFINITY).to_bits() == (-std::f128::consts::FRAC_PI_4).to_bits());
    ensure!(f128::INFINITY.atan2(f128::NEG_INFINITY).to_bits() == 0x40002d97c7f3321d234f272993d1414au128);
    ensure!(f128::MIN_POSITIVE.atan2(1.0).to_bits() == f128::MIN_POSITIVE.to_bits());
    ensure!(f128::from_bits(1).atan2(1.0).to_bits() == 1);
    ensure!(f128::NAN.atan2(1.0).is_nan() && 1.0f128.atan2(f128::NAN).is_nan());
    // Binary128 inverse trig references rounded from mpmath at 350 decimal digits.
    for (argument_bits, asin_bits, acos_bits) in [
        (0x00000000000000000000000000000000u128, 0x00000000000000000000000000000000u128, 0x3fff921fb54442d18469898cc51701b8u128),
        (0x3f9b0000000000000000000000000000u128, 0x3f9b0000000000000000000000000000u128, 0x3fff921fb54442d18469898cc516f1b8u128),
        (0xbf9b0000000000000000000000000000u128, 0xbf9b0000000000000000000000000000u128, 0x3fff921fb54442d18469898cc51711b8u128),
        (0x3ffc0000000000000000000000000000u128, 0x3ffc00abe0c129e1e0be7587724ea14eu128, 0x3fff720a392c1d954851badbd6cd2d8eu128),
        (0xbffc0000000000000000000000000000u128, 0xbffc00abe0c129e1e0be7587724ea14eu128, 0x3fffb235315c680dc081583db360d5e2u128),
        (0x3ffd0000000000000000000000000000u128, 0x3ffd02be9ce0b87cd1e5d09da2e0f042u128, 0x3fff51700e0c14b24ff015655c5ec5a8u128),
        (0xbffd0000000000000000000000000000u128, 0xbffd02be9ce0b87cd1e5d09da2e0f042u128, 0x3fffd2cf5c7c70f0b8e2fdb42dcf3dc9u128),
        (0x3ffe0000000000000000000000000000u128, 0x3ffe0c152382d73658465bb32e0f567bu128, 0x3fff0c152382d73658465bb32e0f567bu128),
        (0xbffe0000000000000000000000000000u128, 0xbffe0c152382d73658465bb32e0f567bu128, 0x40000c152382d73658465bb32e0f567bu128),
        (0x3ffe8000000000000000000000000000u128, 0x3ffeb235315c680dc081583db360d5e2u128, 0x3ffe720a392c1d954851badbd6cd2d8eu128),
        (0xbffe8000000000000000000000000000u128, 0xbffeb235315c680dc081583db360d5e2u128, 0x4000359d26f93b6c32551ad5cf63b655u128),
        (0x3ffee666666666666666666666666666u128, 0x3fff40d41159f3409eefe7ff923a94c2u128, 0x3ffd452e8fa93e4395e68634cb71b3d7u128),
        (0xbffee666666666666666666666666666u128, 0xbfff40d41159f3409eefe7ff923a94c2u128, 0x40006979e34f1b0911acb8c62ba8cb3du128),
        (0x3ffefffffffffffffffffffffffffffeu128, 0x3fff921fb54442d182ff7fa65d2344efu128, 0x3fc76a09e667f3bcc908b2fb1366ea96u128),
        (0xbffefffffffffffffffffffffffffffeu128, 0xbfff921fb54442d182ff7fa65d2344efu128, 0x4000921fb54442d183b48499911d2354u128),
        (0x3fff0000000000000000000000000000u128, 0x3fff921fb54442d18469898cc51701b8u128, 0x00000000000000000000000000000000u128),
        (0xbfff0000000000000000000000000000u128, 0xbfff921fb54442d18469898cc51701b8u128, 0x4000921fb54442d18469898cc51701b8u128),
        (0x3ffdffffffffffffffffffffffffffffu128, 0x3ffe0c152382d73658465bb32e0f567au128, 0x3fff0c152382d73658465bb32e0f567bu128),
        (0x3ffe0000000000000000000000000001u128, 0x3ffe0c152382d73658465bb32e0f567cu128, 0x3fff0c152382d73658465bb32e0f567au128),
        (0x3ffee666666666666666666666666665u128, 0x3fff40d41159f3409eefe7ff923a94c1u128, 0x3ffd452e8fa93e4395e68634cb71b3ddu128),
        (0x3ffee666666666666666666666666667u128, 0x3fff40d41159f3409eefe7ff923a94c4u128, 0x3ffd452e8fa93e4395e68634cb71b3d1u128),
    ] {
        let argument = f128::from_bits(argument_bits);
        let actual_asin = std::hint::black_box(argument).asin().to_bits();
        let actual_acos = std::hint::black_box(argument).acos().to_bits();
        if actual_asin.abs_diff(asin_bits) > 16 || actual_acos.abs_diff(acos_bits) > 16 {
            return Err(format!("f128 asin/acos({argument_bits:032x}) = {actual_asin:032x}/{actual_acos:032x}, expected {asin_bits:032x}/{acos_bits:032x}"));
        }
    }
    ensure!((-0.0f128).asin().to_bits() == (-0.0f128).to_bits());
    ensure!(f128::from_bits(1).asin().to_bits() == 1);
    ensure!(f128::NAN.asin().is_nan() && f128::NAN.acos().is_nan());
    ensure!(f128::INFINITY.asin().is_nan() && f128::NEG_INFINITY.acos().is_nan());
    ensure!((1.0f128 + f128::EPSILON).asin().is_nan());
    ensure!((-1.0f128 - f128::EPSILON).acos().is_nan());
    // Binary128 erf/erfc references rounded from mpmath at 350 decimal digits.
    for (argument_bits, erf_bits, erfc_bits) in [
        (0x00000000000000000000000000000000u128, 0x00000000000000000000000000000000u128, 0x3fff0000000000000000000000000000u128),
        (0x3ffc0000000000000000000000000000u128, 0x3ffc1f5e1a35c3b89742db5924f83cf1u128, 0x3ffeb82879728f11da2f4929b6c1f0c4u128),
        (0x3ffe0000000000000000000000000000u128, 0x3ffe0a7ef5c18edd22bd013e346344f5u128, 0x3ffdeb02147ce245ba85fd8397397616u128),
        (0x3fff0000000000000000000000000000u128, 0x3ffeaf767a741088ac6d0110fdbb0d27u128, 0x3ffc4226162fbddd4e4bfbbc0913cb64u128),
        (0x3fff3d70a3d70a3d70a3d70a3d70a3d7u128, 0x3ffed74c749cb9bef8868a17968fbf34u128, 0x3ffb459c5b1a32083bcbaf434b820661u128),
        (0x3fff4000000000000000000000000000u128, 0x3ffed8865d98abe0080c4ed411a2c9c6u128, 0x3ffb3bcd133aa0ffbf9d895f72e9b1d3u128),
        (0x3fff428f5c28f5c28f5c28f5c28f5c29u128, 0x3ffed9b8867e51082222e840ad2b9a27u128, 0x3ffb323bcc0d77beeee8bdfa96a32ec9u128),
        (0x3fff8000000000000000000000000000u128, 0x3ffeeea5557137adfb1e86ee834da4ceu128, 0x3ffa15aaa8ec85204e179117cb25b327u128),
        (0x40000000000000000000000000000000u128, 0x3ffefd9ae142795e332e500320973468u128, 0x3ff7328f5ec350e668d7fe6fb465cc11u128),
        (0x40008000000000000000000000000000u128, 0x3ffefffd1ac4135f97babe87b35b3bd6u128, 0x3fef729df6503422a0bc26526214d0a4u128),
        (0x40014000000000000000000000000000u128, 0x3ffefffffffffc9e7cb14c1118ed942bu128, 0x3fd7b0c1a759f7738935ea5dea8e17aau128),
        (0x4001c000000000000000000000000000u128, 0x3ffeffffffffffffffffff9ad75fb241u128, 0x3fb494a28136fa7315247e79c160e7e4u128),
        (0x40020000000000000000000000000000u128, 0x3ffefffffffffffffffffffffffe38b0u128, 0x3f9ec74fc41217dfb76b800fa2d891d1u128),
        (0x40024000000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0x3f6a7d8a7f2a8a2cf9d37388c15c764du128),
        (0x40034000000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0x3db8b54f244df93dea4d2148f7283e4du128),
        (0x40049000000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0x31e1bb698f7a0b1ba4b7d4efa35359f9u128),
        (0x40059000000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0x079c7ea8a677bba872c483300ff9aee0u128),
        (0x4005a800000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0x00a540a28bc595a90cb5e7dda9bcb7d2u128),
        (0x4005aa00000000000000000000000000u128, 0x3fff0000000000000000000000000000u128, 0x000c05adad9ddfbecb52f2ca948fe462u128),
        (0x4005aa66666666666666666666666666u128, 0x3fff0000000000000000000000000000u128, 0x000000001383aea579edc351b945e355u128),
        (0x4005ab33333333333333333333333333u128, 0x3fff0000000000000000000000000000u128, 0x00000000000000000000000068a86d69u128),
        (0x4005ab9999999999999999999999999au128, 0x3fff0000000000000000000000000000u128, 0x00000000000000000000000000000001u128),
        (0x4005abcccccccccccccccccccccccccdu128, 0x3fff0000000000000000000000000000u128, 0x00000000000000000000000000000000u128),
        (0x3f9b0000000000000000000000000000u128, 0x3f9b20dd750429b6d11ae3a914fed7feu128, 0x3ffeffffffffffffffffffffffffdbe4u128),
        (0x00000000000000000000000000000001u128, 0x00000000000000000000000000000001u128, 0x3fff0000000000000000000000000000u128),
        (0xbffe0000000000000000000000000000u128, 0xbffe0a7ef5c18edd22bd013e346344f5u128, 0x3fff853f7ae0c76e915e809f1a31a27bu128),
        (0xbfff4000000000000000000000000000u128, 0xbffed8865d98abe0080c4ed411a2c9c6u128, 0x3fffec432ecc55f00406276a08d164e3u128),
        (0xc0000000000000000000000000000000u128, 0xbffefd9ae142795e332e500320973468u128, 0x3ffffecd70a13caf19972801904b9a34u128),
        (0xc0014000000000000000000000000000u128, 0xbffefffffffffc9e7cb14c1118ed942bu128, 0x3ffffffffffffe4f3e58a6088c76ca16u128),
        (0xc0024000000000000000000000000000u128, 0xbfff0000000000000000000000000000u128, 0x40000000000000000000000000000000u128),
    ] {
        let argument = f128::from_bits(argument_bits);
        let actual_erf = std::hint::black_box(argument).erf().to_bits();
        let actual_erfc = std::hint::black_box(argument).erfc().to_bits();
        if actual_erf.abs_diff(erf_bits) > 16 || actual_erfc.abs_diff(erfc_bits) > 16 {
            return Err(format!("f128 erf/erfc({argument_bits:032x}) = {actual_erf:032x}/{actual_erfc:032x}, expected {erf_bits:032x}/{erfc_bits:032x}"));
        }
    }
    ensure!((-0.0f128).erf().to_bits() == (-0.0f128).to_bits());
    ensure!(f128::from_bits(1).erf().to_bits() == 1);
    ensure!(f128::from_bits(0x4005ab9999999999999999999999999a).erfc().to_bits() == 1);
    ensure!(f128::from_bits(0x4005abcccccccccccccccccccccccccd).erfc().to_bits() == 0);
    ensure!(f128::INFINITY.erf() == 1.0 && f128::NEG_INFINITY.erf() == -1.0);
    ensure!(f128::INFINITY.erfc() == 0.0 && f128::NEG_INFINITY.erfc() == 2.0);
    ensure!(f128::NAN.erf().is_nan() && f128::NAN.erfc().is_nan());
    for &(argument_bits, gamma_bits, lgamma_bits, expected_sign) in gammaf128_reference::CASES {
        let argument = f128::from_bits(argument_bits);
        let actual_gamma = std::hint::black_box(argument).gamma().to_bits();
        let (actual_log, actual_sign) = std::hint::black_box(argument).ln_gamma();
        if actual_gamma.abs_diff(gamma_bits) > 16
            || actual_log.to_bits().abs_diff(lgamma_bits) > 16
            || actual_sign != expected_sign
        {
            return Err(format!("f128 gamma/ln_gamma({argument_bits:032x}) = {actual_gamma:032x}/{:032x}, sign {actual_sign}; expected {gamma_bits:032x}/{lgamma_bits:032x}, sign {expected_sign}", actual_log.to_bits()));
        }
    }
    ensure!(5.0f128.gamma() == 24.0);
    ensure!(0.0f128.gamma() == f128::INFINITY);
    ensure!((-0.0f128).gamma() == f128::NEG_INFINITY);
    ensure!((-1.0f128).gamma().is_nan());
    ensure!(f128::NAN.gamma().is_nan() && f128::NAN.ln_gamma().0.is_nan());
    ensure!(f128::INFINITY.gamma() == f128::INFINITY);
    ensure!(f128::NEG_INFINITY.gamma().is_nan());
    ensure!(f128::NEG_INFINITY.ln_gamma().0 == f128::INFINITY);
    ensure!((-0.0f128).ln_gamma().1 == -1 && 0.0f128.ln_gamma().1 == 1);
    let (half_log16, half_sign16) = (-0.5f16).ln_gamma();
    ensure!(((-0.5f16).gamma() as f32 + 3.5449077).abs() < 0.01);
    ensure!(((half_log16 as f32) - 1.2655121).abs() < 0.01 && half_sign16 == -1);
    ensure!(5.0f16.gamma() == 24.0 && (-1.0f16).gamma().is_nan());
    ensure!((-0.0f16).gamma().is_infinite() && (-0.0f16).gamma().is_sign_negative());
    let (half_log32, half_sign32) = (-0.5f32).ln_gamma();
    ensure!(((-0.5f32).gamma() + 3.5449077).abs() < 1e-5);
    ensure!((half_log32 - 1.2655121).abs() < 1e-5 && half_sign32 == -1);
    ensure!(5.0f32.gamma() == 24.0 && (-1.0f32).gamma().is_nan());
    ensure!((-0.0f32).gamma().is_infinite() && (-0.0f32).gamma().is_sign_negative());
    let (half_log64, half_sign64) = (-0.5f64).ln_gamma();
    ensure!(((-0.5f64).gamma() + 3.544907701811032).abs() < 1e-13);
    ensure!((half_log64 - 1.2655121234846454).abs() < 1e-13 && half_sign64 == -1);
    ensure!(5.0f64.gamma() == 24.0 && (-1.0f64).gamma().is_nan());
    ensure!((-0.0f64).gamma().is_infinite() && (-0.0f64).gamma().is_sign_negative());
    ensure!(f16::NAN.gamma().is_nan() && f32::NAN.gamma().is_nan() && f64::NAN.gamma().is_nan());

    let shared = Arc::new(Mutex::new(40));
    let other = Arc::clone(&shared);
    *other.lock().map_err(text)? += 2;
    ensure!(Arc::strong_count(&shared) == 2);
    ensure!(*shared.lock().map_err(text)? == 42);
    Ok(())
}

fn btree_range_regression() -> Check {
    let ordered: BTreeMap<_, _> = (0..200u32).map(|key| (key, key)).collect();
    ensure!(ordered.range(198..200).map(|(&key, _)| key).collect::<Vec<_>>() == [198, 199]);
    let unbounded = ordered.range(198..).map(|(&key, _)| key).collect::<Vec<_>>();
    ensure!(unbounded == [198, 199]);
    Ok(())
}

#[cfg(not(panic = "unwind"))]
fn unwind_check() -> Check {
    Err("built with panic=abort".into())
}

/// Unwinds through `depth` frames that each own a heap value and keep a
/// running total in registers across the call.
#[cfg(panic = "unwind")]
#[inline(never)]
fn unwind_descend(depth: u32, drops: &AtomicI32, limit: &[u32]) -> u32 {
    struct Count<'a>(&'a AtomicI32, Vec<u32>);
    impl Drop for Count<'_> {
        fn drop(&mut self) {
            self.0.fetch_add(self.1.len() as i32, Ordering::SeqCst);
        }
    }
    let guard = Count(drops, vec![depth; 3]);
    if depth == 0 {
        // Out-of-bounds index: the panic starts inside `core`.
        return limit[limit.len() + guard.1.len()];
    }
    unwind_descend(depth - 1, drops, limit) + guard.1[0]
}

#[cfg(panic = "unwind")]
#[repr(align(16))]
struct UnwindAligned([u8; 32]);

#[cfg(panic = "unwind")]
#[inline(never)]
fn unwind_index(limit: &[u32], index: usize) -> u32 {
    limit[index]
}

/// The over-aligned local makes the compiler realign this frame, so its saved
/// registers are not at a fixed distance from the caller's frame.
#[cfg(panic = "unwind")]
#[inline(never)]
fn unwind_realigned(a: u32, b: u32, c: u32, d: u32, limit: &[u32]) -> u32 {
    let mut block = UnwindAligned([a as u8; 32]);
    let first = std::hint::black_box(&mut block).0[1] as usize;
    let value = unwind_index(limit, limit.len() + (first & 1));
    value + a * 3 + b * 5 + c * 7 + d * 11 + block.0[3] as u32
}

/// Keeps six values live across a panic that unwinds through a realigned
/// frame, then folds them so a lost register changes the result.
#[cfg(panic = "unwind")]
#[inline(never)]
fn unwind_through_realigned(seed: u32, limit: &[u32]) -> Option<u32> {
    use std::hint::black_box;
    let (a, b, c) = (black_box(seed + 3), black_box(seed * 5), black_box(seed ^ 0x1234));
    let (d, e, f) = (black_box(seed << 3), black_box(!seed), black_box(seed.rotate_right(5)));
    let caught = std::panic::catch_unwind(|| unwind_realigned(a, b, c, d, limit));
    caught.is_err().then(|| a ^ b.rotate_left(1) ^ c.rotate_left(2) ^ d.rotate_left(3) ^ e.rotate_left(4) ^ f.rotate_left(5))
}

#[cfg(panic = "unwind")]
fn unwind_check() -> Check {
    use std::panic::{self, AssertUnwindSafe};

    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = (|| -> Check {
        // Values live across the catch must survive in callee-saved registers.
        let seed = env::args().count() as u32;
        let (a, b, c, d) = (seed + 11, seed * 7, seed ^ 0x55aa, seed.rotate_left(9));

        let caught = panic::catch_unwind(|| -> u32 { panic!("static message") });
        let payload = caught.err().ok_or("static panic was not caught")?;
        ensure!(payload.downcast_ref::<&str>() == Some(&"static message"));

        let caught = panic::catch_unwind(|| -> u32 { panic!("value {}", seed + 41) });
        let payload = caught.err().ok_or("formatted panic was not caught")?;
        ensure!(payload.downcast_ref::<String>() == Some(&format!("value {}", seed + 41)));

        let drops = AtomicI32::new(0);
        let limit = vec![seed; 2];
        let caught = panic::catch_unwind(AssertUnwindSafe(|| unwind_descend(40, &drops, &limit)));
        ensure!(caught.is_err());
        ensure!(drops.load(Ordering::SeqCst) == 41 * 3);

        ensure!(panic::catch_unwind(|| seed + 1).ok() == Some(seed + 1));

        let folded = (seed + 3)
            ^ (seed * 5).rotate_left(1)
            ^ (seed ^ 0x1234).rotate_left(2)
            ^ (seed << 3).rotate_left(3)
            ^ (!seed).rotate_left(4)
            ^ seed.rotate_right(5).rotate_left(5);
        ensure!(unwind_through_realigned(seed, &limit) == Some(folded));

        // Catch, then continue the same panic into an outer catch.
        let outer = panic::catch_unwind(|| {
            let inner = panic::catch_unwind(|| panic!("inner")).unwrap_err();
            panic::resume_unwind(inner)
        });
        let payload = outer.err().ok_or("resumed panic was not caught")?;
        ensure!(payload.downcast_ref::<&str>() == Some(&"inner"));

        let shared = Arc::new(Mutex::new(seed));
        let worker = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || {
                let _held = shared.lock().unwrap();
                panic!("worker");
            })
        };
        let payload = worker.join().err().ok_or("worker panic did not reach join")?;
        ensure!(payload.downcast_ref::<&str>() == Some(&"worker"));
        ensure!(shared.is_poisoned());
        ensure!(thread::spawn(move || seed + 2).join().ok() == Some(seed + 2));

        ensure!((a, b, c, d) == (seed + 11, seed * 7, seed ^ 0x55aa, seed.rotate_left(9)));
        Ok(())
    })();
    panic::set_hook(hook);
    result
}

fn portable_simd_check() -> Check {
    let base = env::args().count() as u32;
    let values = Simd::from_array([base, base + 1, base + 2, base + 3]);
    let sum = values + Simd::splat(base);
    ensure!(sum.to_array() == [base * 2, base * 2 + 1, base * 2 + 2, base * 2 + 3]);
    let greater = values.simd_gt(Simd::splat(base + 1));
    ensure!(greater.to_array() == [false, false, true, true]);
    ensure!(greater.select(values, Simd::splat(0)).to_array() == [0, 0, base + 2, base + 3]);
    let floats = Simd::from_array([base as f32, 2.0, 3.0, 4.0]);
    ensure!((floats * Simd::splat(0.5)).to_array() == [base as f32 * 0.5, 1.0, 1.5, 2.0]);
    let wide = Simd::<u64, 2>::from_array([base as u64, (base as u64) << 32]);
    ensure!((wide * Simd::splat(3)).to_array() == [base as u64 * 3, (base as u64 * 3) << 32]);
    let narrow = Simd::<i16, 8>::from_array([0, 1, 2, 3, 4, 5, 6, 7]);
    ensure!((narrow + Simd::splat(base as i16)).to_array()
        == [base as i16, base as i16 + 1, base as i16 + 2, base as i16 + 3,
            base as i16 + 4, base as i16 + 5, base as i16 + 6, base as i16 + 7]);
    let short = [base as u8, 2, 3];
    ensure!(Simd::<u8, 16>::load_or_default(&short).to_array()
        == [base as u8, 2, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let doubles = Simd::<f64, 2>::from_array([base as f64, 3.0]);
    ensure!((doubles * Simd::splat(0.5)).to_array() == [base as f64 * 0.5, 1.5]);
    let indices = Simd::from_array([3usize, 99, 1, 0]);
    let source = [base, base + 10, base + 20, base + 30];
    ensure!(Simd::<u32, 4>::gather_or_default(&source, indices).to_array()
        == [base + 30, 0, base + 10, base]);
    let mask = Mask::<isize, 4>::from_array([true, false, true, true]);
    ensure!(Simd::<u32, 4>::gather_select(&source, mask, indices, Simd::splat(42)).to_array()
        == [base + 30, 42, base + 10, base]);
    let mut target = [0u32; 4];
    Simd::from_array([base + 1, base + 2, base + 3, base + 4]).scatter(&mut target, indices);
    ensure!(target == [base + 4, base + 3, 0, base + 1]);
    Simd::from_array([base + 5, base + 6, base + 7, base + 8])
        .scatter_select(&mut target, mask, indices);
    ensure!(target == [base + 8, base + 7, 0, base + 5]);
    Ok(())
}

#[inline(never)]
fn backtrace_capture() -> Backtrace {
    Backtrace::force_capture()
}

/// Repeats upstream's concurrent `create_dir_all` race. A watchdog reports the
/// stage each worker reached if a round stops making progress.
fn thread_stress() -> Check {
    use std::sync::atomic::AtomicUsize;
    static ROUND: AtomicUsize = AtomicUsize::new(0);
    static MAIN: AtomicUsize = AtomicUsize::new(0);
    static WORKERS: [AtomicUsize; 8] = [const { AtomicUsize::new(0) }; 8];
    thread::spawn(|| loop {
        let before = ROUND.load(Ordering::Relaxed);
        thread::sleep(Duration::from_secs(30));
        if ROUND.load(Ordering::Relaxed) == before {
            let workers: Vec<usize> = WORKERS.iter().map(|w| w.load(Ordering::Relaxed)).collect();
            let line = format!(
                "FAIL thread-stress: stalled in round {before}, main stage {}, workers {workers:?}\n",
                MAIN.load(Ordering::Relaxed)
            );
            let _ = fs::write(RESULT_FILE, &line);
            print!("{line}");
            process::exit(1);
        }
    });
    let rounds = env::args().nth(3).and_then(|count| count.parse().ok()).unwrap_or(200);
    for round in 0..rounds {
        let root = env::temp_dir().join(format!("novus-stress-{round}"));
        let mut dir = root.clone();
        for _ in 0..10 {
            dir.push("a");
        }
        for worker in &WORKERS {
            worker.store(0, Ordering::Relaxed);
        }
        MAIN.store(1, Ordering::Relaxed);
        let workers: Vec<_> = (0..8)
            .map(|index| {
                let dir = dir.clone();
                thread::spawn(move || {
                    WORKERS[index].store(1, Ordering::Relaxed);
                    let result = fs::create_dir_all(&dir);
                    WORKERS[index].store(2, Ordering::Relaxed);
                    result
                })
            })
            .collect();
        for (index, worker) in workers.into_iter().enumerate() {
            MAIN.store(10 + index, Ordering::Relaxed);
            worker.join().map_err(|_| "stress worker panicked")?.map_err(text)?;
        }
        MAIN.store(2, Ordering::Relaxed);
        fs::remove_dir_all(&root).map_err(text)?;
        ROUND.store(round + 1, Ordering::Relaxed);
        if round % 10 == 9 {
            println!("stress round {}", round + 1);
        }
    }
    Ok(())
}

fn backtrace_check() -> Check {
    let trace = backtrace_capture();
    ensure!(trace.status() == BacktraceStatus::Captured);
    let rendered = format!("{trace}");
    ensure!(rendered.contains(" hunk 0+$"));
    println!("{rendered}");
    // Names need `stdcheck.sym` beside the program.
    ensure!(rendered.contains("stdcheck::backtrace_capture"));
    let worker = thread::spawn(backtrace_capture).join().map_err(|_| "backtrace worker panicked")?;
    ensure!(worker.status() == BacktraceStatus::Captured);
    ensure!(format!("{worker:?}").contains(" hunk 0+$"));
    ensure!(format!("{worker:?}").contains("stdcheck::backtrace_capture"));
    Ok(())
}

fn environment() -> Check {
    fn mark(stage: &str) {
        println!("env: {stage}");
    }
    mark("set");
    // SAFETY: this program has only one task.
    unsafe { env::set_var("RUST_STD_TEST", "héllo") };
    mark("read");
    ensure!(env::var("RUST_STD_TEST").map_err(text)? == "héllo");
    mark("enumerate");
    ensure!(env::vars_os().any(|(name, value)| name == "RUST_STD_TEST" && value == "héllo"));
    mark("remove");
    // SAFETY: this program has only one task.
    unsafe { env::remove_var("RUST_STD_TEST") };
    mark("enumerate removed");
    ensure!(env::var("RUST_STD_TEST").is_err());
    ensure!(!env::vars_os().any(|(name, _)| name == "RUST_STD_TEST"));
    // The same name check guards GetVar and older SetVar releases.
    ensure!(env::var_os("RUST//BAD").is_none());
    mark("paths");
    let paths = ["SYS:C", "RAM:Tools", "T:héllo"];
    let joined = env::join_paths(paths).map_err(text)?;
    ensure!(joined == "SYS:C;RAM:Tools;T:héllo");
    ensure!(env::split_paths(&joined).collect::<Vec<_>>() == paths.map(std::path::PathBuf::from));
    ensure!(env::join_paths(["SYS:C;RAM:Tools"]).is_err());
    let old_home = env::var_os("HOME");
    unsafe { env::set_var("HOME", "SYS:") };
    ensure!(env::home_dir() == Some(std::path::PathBuf::from("SYS:")));
    if let Some(home) = old_home {
        unsafe { env::set_var("HOME", home) };
    } else {
        unsafe { env::remove_var("HOME") };
    }
    mark("long value");
    let dos = Dos::open(0).ok_or("cannot open dos.library")?;
    for length in [300, 70_000] {
        let long = "x".repeat(length);
        // Direct DOS mutation bypasses std's change cache and exercises GetVar.
        let created = unsafe { dos::SetVar(dos.raw(), c"RUST_STD_LONG_NATIVE".as_ptr().cast(),
            long.as_ptr().cast(), length as i32, 0x200) };
        ensure!(created != 0);
        let result = (|| -> Check {
            ensure!(env::var("RUST_STD_LONG_NATIVE").map_err(text)? == long);
            ensure!(env::vars_os().any(|(name, value)| name == "RUST_STD_LONG_NATIVE" && value == long.as_str()));
            Ok(())
        })();
        let deleted = unsafe { dos::DeleteVar(dos.raw(), c"RUST_STD_LONG_NATIVE".as_ptr().cast(), 0x200) };
        ensure!(deleted != 0);
        result?;
    }
    mark("cross-thread set");
    let barrier = Arc::new(Barrier::new(2));
    let worker_barrier = Arc::clone(&barrier);
    let worker = thread::spawn(move || {
        worker_barrier.wait();
        (env::var("RUST_STD_CROSS"), env::vars_os().any(|(name, value)| {
            name == "RUST_STD_CROSS" && value == "shared"
        }))
    });
    // SAFETY: worker waits at barrier before reading the environment.
    unsafe { env::set_var("RUST_STD_CROSS", "shared") };
    barrier.wait();
    let (value, enumerated) = worker.join().map_err(|_| "thread panicked")?;
    ensure!(value.map_err(text)? == "shared" && enumerated);
    mark("cross-thread remove");
    let barrier = Arc::new(Barrier::new(2));
    let worker_barrier = Arc::clone(&barrier);
    let worker = thread::spawn(move || {
        worker_barrier.wait();
        (env::var("rust_std_cross"), env::vars_os().any(|(name, _)| name == "RUST_STD_CROSS"))
    });
    // SAFETY: worker waits at barrier before reading the environment.
    unsafe { env::remove_var("RUST_STD_CROSS") };
    barrier.wait();
    let (value, enumerated) = worker.join().map_err(|_| "thread panicked")?;
    ensure!(value.is_err() && !enumerated);
    mark("threads share one environment");
    // In a child, where NOVUS_ENV_BASE is a local variable before the program
    // starts, with an alias and a binary variable whose lv_Flags are the
    // application's, which the child must get as they are here.
    let dos = Dos::open(0).ok_or("cannot open dos.library")?;
    let status = unsafe {
        ensure!(dos::SetVar(dos.raw(), ENV_ALIAS.as_ptr().cast(), c"Echo alias-ok".as_ptr().cast(), -1,
            (t::LV_ALIAS | t::GVF_LOCAL_ONLY) as i32) != 0);
        ensure!(dos::SetVar(dos.raw(), ENV_BINARY.as_ptr().cast(), ENV_BINARY_VALUE.as_ptr().cast(),
            ENV_BINARY_VALUE.len() as i32, (t::LV_VAR | t::GVF_LOCAL_ONLY) as i32) != 0);
        let binary = dos::FindVar(dos.raw(), ENV_BINARY.as_ptr().cast(), t::LV_VAR);
        ensure!(!binary.is_null());
        (*binary).lv_Flags = ENV_BINARY_FLAGS;
        let status = process::Command::new(env::current_exe().map_err(text)?)
            .arg("--novus-child-env-threads").env("NOVUS_ENV_BASE", "base").status().map_err(text);
        dos::DeleteVar(dos.raw(), ENV_ALIAS.as_ptr().cast(), t::LV_ALIAS | t::GVF_LOCAL_ONLY);
        dos::DeleteVar(dos.raw(), ENV_BINARY.as_ptr().cast(), t::LV_VAR | t::GVF_LOCAL_ONLY);
        status?
    };
    ensure!(status.code() == Some(15));
    let flags = t::LDF_ASSIGNS | t::LDF_VOLUMES | t::LDF_READ;
    let t_present = unsafe {
        let list = dos::LockDosList(dos.raw(), flags);
        ensure!(!list.is_null());
        let assign = dos::FindDosEntry(dos.raw(), list, c"T".as_ptr().cast(), t::LDF_ASSIGNS);
        let volume = dos::FindDosEntry(dos.raw(), list, c"T".as_ptr().cast(), t::LDF_VOLUMES);
        println!("env T assign={} volume={}", !assign.is_null(), !volume.is_null());
        dos::UnLockDosList(dos.raw(), flags);
        !assign.is_null() || !volume.is_null()
    };
    mark("temp dir");
    let temporary = env::temp_dir();
    println!("env temp dir: {}", temporary.display());
    if !t_present {
        ensure!(temporary == Path::new("RAM:"));
    }
    mark("temp dir metadata");
    ensure!(temporary.is_dir());
    mark("temp dir metadata done");
    let probe = temporary.join(format!("novus-stdcheck-{}", process::id()));
    mark("temp dir write");
    fs::write(&probe, b"temporary data").map_err(text)?;
    mark("temp dir read");
    ensure!(fs::read(&probe).map_err(text)? == b"temporary data");
    mark("temp dir remove");
    fs::remove_file(&probe).map_err(text)?;
    mark("done");
    Ok(())
}

const ENV_ALIAS: &std::ffi::CStr = c"NovusEnvAlias";
const ENV_BINARY: &std::ffi::CStr = c"NovusEnvBinary";
const ENV_BINARY_VALUE: &[u8] = b"a\nb\0c";
const ENV_BINARY_FLAGS: u16 = 0x5a5a;

/// What a command prints to standard output, by line.
fn command_lines(command: &str, file: &str) -> Result<Vec<String>, String> {
    let output = fs::File::create(file).map_err(text)?;
    let status = process::Command::new(command).stdout(output).status().map_err(text)?;
    let listing = fs::read_to_string(file).map_err(text)?;
    let _ = fs::remove_file(file);
    ensure!(status.success());
    Ok(listing.lines().map(str::to_owned).collect())
}

/// The NOVUS_ENV_ local variables a command started now gets, sorted, and
/// its `ENV_ALIAS` alias, as the Shell's internal `Set` and `Alias` list them.
/// A third copy of this program would not fit in the smallest setup.
fn env_command(file: &str) -> Result<(Vec<(String, String)>, Option<String>), String> {
    let mut variables: Vec<_> = command_lines("Set", file)?.iter().filter_map(|line| {
        let (name, value) = line.split_once(char::is_whitespace)?;
        Some((name.to_owned(), value.trim().to_owned()))
    }).filter(|(name, _)| name.starts_with("NOVUS_ENV_")).collect();
    variables.sort();
    let alias = command_lines("Alias", file)?.iter().find(|line| line.starts_with("NovusEnvAlias"))
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "));
    Ok((variables, alias))
}

/// Run as a child with NOVUS_ENV_BASE among its process's local variables:
/// every thread sees that variable and every change any thread makes, and so
/// does a command started on any thread. The parent's alias and binary
/// variable are here as they are there.
fn env_threads() -> Check {
    let dos = Dos::open(0).ok_or("cannot open dos.library")?;
    // SAFETY: this process's own entries, which nothing changes meanwhile.
    let (alias, binary) = unsafe {
        let read = |entry: *mut t::LocalVar| (!entry.is_null()).then(|| ((*entry).lv_Flags,
            std::slice::from_raw_parts((*entry).lv_Value.cast::<u8>(), (*entry).lv_Len as usize).to_vec()));
        (read(dos::FindVar(dos.raw(), ENV_ALIAS.as_ptr().cast(), t::LV_ALIAS)),
            read(dos::FindVar(dos.raw(), ENV_BINARY.as_ptr().cast(), t::LV_VAR)))
    };
    println!("env threads: alias {alias:?}, binary {binary:?}");
    ensure!(alias.is_some_and(|(_, value)| value == b"Echo alias-ok"));
    ensure!(binary == Some((ENV_BINARY_FLAGS, ENV_BINARY_VALUE.to_vec())));
    let all: Vec<(String, String)> = [("NOVUS_ENV_AFTER", "after"), ("NOVUS_ENV_BASE", "base"),
        ("NOVUS_ENV_BEFORE", "before"), ("NOVUS_ENV_THREAD", "thread")]
        .map(|(name, value)| (name.to_owned(), value.to_owned())).into();
    let all = (all, Some("NovusEnvAlias Echo alias-ok".to_owned()));
    ensure!(env::var("NOVUS_ENV_BASE").map_err(text)? == "base");
    // SAFETY: no other thread exists yet.
    unsafe { env::set_var("NOVUS_ENV_BEFORE", "before") };
    let (ready_tx, ready_rx) = mpsc::channel();
    let (go_tx, go_rx) = mpsc::channel::<()>();
    let worker = thread::spawn(move || {
        let seen = (env::var("NOVUS_ENV_BASE").ok(), env::var("NOVUS_ENV_BEFORE").ok(),
            env::vars().any(|(name, value)| name == "NOVUS_ENV_BASE" && value == "base"));
        let _ = ready_tx.send(());
        let _ = go_rx.recv();
        let after = env::var("NOVUS_ENV_AFTER").ok();
        // SAFETY: the main thread waits in join and touches no variable.
        unsafe { env::set_var("NOVUS_ENV_THREAD", "thread") };
        (seen, after, env_command("RAM:novus-env-thread.txt"))
    });
    ready_rx.recv().map_err(text)?;
    // SAFETY: the thread waits for `go` and reads nothing meanwhile.
    unsafe { env::set_var("NOVUS_ENV_AFTER", "after") };
    go_tx.send(()).map_err(text)?;
    let (seen, after, thread_command) = worker.join().map_err(|_| "thread panicked")?;
    let main_command = env_command("RAM:novus-env-main.txt");
    println!("env threads: thread saw {seen:?}, after {after:?}, its command {thread_command:?}; \
        main sees {:?}, its command {main_command:?}", env::var("NOVUS_ENV_THREAD").ok());
    ensure!(seen == (Some("base".into()), Some("before".into()), true));
    ensure!(after.as_deref() == Some("after"));
    ensure!(env::var("NOVUS_ENV_THREAD").map_err(text)? == "thread");
    ensure!(env::vars().any(|(name, value)| name == "NOVUS_ENV_THREAD" && value == "thread"));
    ensure!(thread_command? == all);
    ensure!(main_command? == all);
    Ok(())
}

fn env_global_shadow() -> Check {
    const GLOBAL_ONLY: u32 = 0x100;
    const LOCAL_ONLY: u32 = 0x200;
    let name = format!(
        "NOVUS_STD_SHADOW_{}_{}",
        process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).map_err(text)?.as_micros()
    );
    let native = std::ffi::CString::new(name.as_str()).map_err(text)?;
    let dos = Dos::open(0).ok_or("cannot open dos.library")?;
    let created = unsafe {
        dos::SetVar(dos.raw(), native.as_ptr().cast(), c"global".as_ptr().cast(), 6, GLOBAL_ONLY as i32)
    };
    if created == 0 {
        return Err(format!("cannot create global variable: DOS error {}", unsafe { dos::IoErr(dos.raw()) }));
    }
    let result = std::panic::catch_unwind(|| -> Check {
        ensure!(env::var(&name).map_err(|error| format!("initial global: {error}"))? == "global");
        // SAFETY: this isolated check has no worker tasks.
        unsafe { env::set_var(&name, "local") };
        ensure!(env::var(&name).map_err(text)? == "local");
        ensure!(env::vars_os().any(|(key, value)| key == name.as_str() && value == "local"));
        let (ready_tx, ready_rx) = mpsc::channel();
        let (resume_tx, resume_rx) = mpsc::channel();
        let worker_name = name.clone();
        let worker = thread::spawn(move || {
            let before = env::var(&worker_name).ok();
            let _ = ready_tx.send(before);
            let _ = resume_rx.recv();
            let after = env::var(&worker_name).ok();
            let enumerated = env::vars_os().any(|(key, value)| key == worker_name.as_str() && value == "global");
            (after, enumerated)
        });
        let worker_before = ready_rx.recv().map_err(text)?;
        // SAFETY: the worker has completed its read and waits for resume.
        let removed = std::panic::catch_unwind(|| unsafe { env::remove_var(&name) });
        resume_tx.send(()).map_err(text)?;
        let (worker_after, worker_enumerated) = worker.join().map_err(|_| "environment worker panicked")?;
        ensure!(removed.is_ok());
        ensure!(worker_before.as_deref() == Some("local"));
        ensure!(worker_after.as_deref() == Some("global") && worker_enumerated);
        ensure!(env::var(&name).map_err(|error| format!("after remove: {error}"))? == "global");
        ensure!(env::vars_os().any(|(key, value)| key == name.as_str() && value == "global"));
        Ok(())
    }).unwrap_or_else(|_| Err("environment mutation panicked".into()));
    unsafe { dos::DeleteVar(dos.raw(), native.as_ptr().cast(), LOCAL_ONLY) };
    if unsafe { dos::DeleteVar(dos.raw(), native.as_ptr().cast(), GLOBAL_ONLY) } == 0 {
        return Err(format!("cannot remove global variable: DOS error {}", unsafe { dos::IoErr(dos.raw()) }));
    }
    result
}

fn process_identity() -> Check {
    let id = std::panic::catch_unwind(process::id).map_err(|_| "process::id panicked")?;
    ensure!(id != 0);
    ensure!(process::id() == id);
    ensure!(thread::spawn(process::id).join().map_err(|_| "thread panicked")? == id);
    Ok(())
}

fn child_command() -> Check {
    let program = env::args().next().ok_or("missing executable path")?;
    let _ = fs::remove_file("SYS:std-child-args.txt");
    let status = process::Command::new(&program)
        .arg("--novus-child")
        .arg("two words")
        .arg("quote\"mark")
        .arg("star*")
        .arg("dollar$")
        .arg("")
        .arg("semi;colon")
        .arg("two  spaces")
        .arg("héllo")
        .arg("star*n")
        .status()
        .map_err(text)?;
    if status.code() != Some(5) {
        let args = fs::read_to_string("SYS:std-child-args.txt").unwrap_or_default();
        return Err(format!("child status {status}, args {args}"));
    }
    let status = process::Command::new(&program)
        .arg("--novus-child")
        .args(["two words", "quote\"mark", "star*", "dollar$", "", "semi;colon", "two  spaces", "héllo", "star*n"])
        .stdin(process::Stdio::null())
        .stdout(process::Stdio::null())
        .status()
        .map_err(text)?;
    ensure!(status.code() == Some(5));
    ensure!(process::Command::new(&program).arg("bad\nline").status()
        .is_err_and(|error| error.kind() == ErrorKind::InvalidInput
            && error.to_string().contains("command argument contains a control character")));
    let cwd = Path::new("SYS:std-child-dir");
    fs::create_dir_all(cwd).map_err(text)?;
    let status = process::Command::new(&program)
        .arg("--novus-child-cwd")
        .current_dir(cwd)
        .status();
    fs::remove_dir(cwd).map_err(text)?;
    ensure!(status.map_err(text)?.code() == Some(6));
    let stdout = "SYS:std-child-out.txt";
    let stderr = "SYS:std-child-err.txt";
    let status = process::Command::new(&program)
        .arg("--novus-child-stdio")
        .stdout(fs::File::create(stdout).map_err(text)?)
        .stderr(fs::File::create(stderr).map_err(text)?)
        .status()
        .map_err(text)?;
    ensure!(status.code() == Some(7));
    let actual_stdout = fs::read(stdout).map_err(text)?;
    let actual_stderr = fs::read(stderr).map_err(text)?;
    if actual_stdout != b"stdout" || actual_stderr != b"stderr" {
        return Err(format!("stdout {actual_stdout:?}, stderr {actual_stderr:?}"));
    }
    fs::remove_file(stdout).map_err(text)?;
    fs::remove_file(stderr).map_err(text)?;
    let stdin = "SYS:std-child-in.txt";
    fs::write(stdin, b"stdin").map_err(text)?;
    let status = process::Command::new(&program)
        .arg("--novus-child-stdin")
        .stdin(fs::File::open(stdin).map_err(text)?)
        .stdout(process::Stdio::null())
        .status()
        .map_err(text)?;
    fs::remove_file(stdin).map_err(text)?;
    ensure!(status.code() == Some(8));
    let before_env = env::var_os("NOVUS_CHILD_TEST");
    let env_status = process::Command::new(&program).arg("--novus-child-env").arg("value")
        .env("NOVUS_CHILD_TEST", "value").status().map_err(text)?;
    ensure!(env_status.code() == Some(14) && env::var_os("NOVUS_CHILD_TEST") == before_env);
    let env_status = process::Command::new(&program).arg("--novus-child-env").arg("last")
        .env("novus_child_test", "first")
        .env("NOVUS_CHILD_TEST", "last")
        .status().map_err(text)?;
    ensure!(env_status.code() == Some(14) && env::var_os("NOVUS_CHILD_TEST") == before_env);
    let mut first_env = process::Command::new(&program).arg("--novus-child-env").arg("first")
        .env("NOVUS_CHILD_TEST", "first").spawn().map_err(text)?;
    let mut second_env = process::Command::new(&program).arg("--novus-child-env").arg("second")
        .env("NOVUS_CHILD_TEST", "second").spawn().map_err(text)?;
    ensure!(first_env.wait().map_err(text)?.code() == Some(14));
    ensure!(second_env.wait().map_err(text)?.code() == Some(14));
    ensure!(env::var_os("NOVUS_CHILD_TEST") == before_env);
    let large = "L".repeat(70_000);
    let large_status = process::Command::new(&program).arg("--novus-child-env-large")
        .env("NOVUS_CHILD_TEST", &large).status().map_err(text)?;
    ensure!(large_status.code() == Some(14) && env::var_os("NOVUS_CHILD_TEST") == before_env);
    // Children copy this process's local variables; removal and clearing act on that copy.
    unsafe { env::set_var("NOVUS_CHILD_TEST", "parent") };
    unsafe { env::set_var("NOVUS_CHILD_OTHER", "other") };
    let child_env = |configure: &dyn Fn(&mut process::Command), mode: &str, expected: &str| {
        let mut command = process::Command::new(&program);
        command.arg(mode).arg(expected);
        configure(&mut command);
        command.status().map(|status| status.code())
    };
    let inherited = child_env(&|_| {}, "--novus-child-env", "parent");
    let removed = child_env(&|command| { command.env_remove("NOVUS_CHILD_TEST"); }, "--novus-child-env-absent", "other");
    let cleared = child_env(&|command| { command.env_clear(); }, "--novus-child-env-absent", "");
    let replaced = child_env(&|command| { command.env_clear().env("NOVUS_CHILD_TEST", "only"); }, "--novus-child-env", "only");
    unsafe { env::remove_var("NOVUS_CHILD_TEST") };
    unsafe { env::remove_var("NOVUS_CHILD_OTHER") };
    ensure!(inherited.map_err(text)? == Some(14));
    ensure!(removed.map_err(text)? == Some(14));
    ensure!(cleared.map_err(text)? == Some(14));
    ensure!(replaced.map_err(text)? == Some(14));
    ensure!(env::var_os("NOVUS_CHILD_TEST") == before_env);
    for name in ["", "A=B", "A//B"] {
        let error = process::Command::new(&program).env(name, "value").status()
            .err().ok_or("invalid child variable name unexpectedly succeeded")?;
        ensure!(error.kind() == ErrorKind::InvalidInput
            && error.to_string().contains("invalid AmigaDOS variable name"));
    }
    Ok(())
}

fn child_command_missing() -> Check {
    let valid = process::Command::new(env::current_exe().map_err(text)?)
        .arg("--novus-child-exit-10")
        .status()
        .map_err(text)?;
    ensure!(valid.code() == Some(10));
    let missing = process::Command::new("SYS:novus-command-that-does-not-exist").status();
    let after = process::Command::new(env::current_exe().map_err(text)?)
        .arg("--novus-child-exit-10")
        .status()
        .map_err(text)?;
    ensure!(after.code() == Some(10));
    ensure!(missing.is_err_and(|error| error.kind() == ErrorKind::NotFound));
    Ok(())
}

fn child_spawn() -> Check {
    let program = env::current_exe().map_err(text)?;
    let mut child = process::Command::new(&program)
        .arg("--novus-child-exit")
        .spawn()
        .map_err(text)?;
    ensure!(child.id() != 0);
    ensure!(child.try_wait().map_err(text)?.is_none_or(|status| status.code() == Some(9)));
    ensure!(child.wait().map_err(text)?.code() == Some(9));
    ensure!(child.wait().map_err(text)?.code() == Some(9));
    child.kill().map_err(text)?;
    let mut slow = process::Command::new(&program)
        .arg("--novus-child-sleep")
        .spawn()
        .map_err(text)?;
    ensure!(slow.try_wait().map_err(text)?.is_none());
    // Kill is a Ctrl-C request. `std` sees it in the child's sleep and exits with 5.
    thread::sleep(Duration::from_millis(200));
    let started = Instant::now();
    slow.kill().map_err(text)?;
    ensure!(slow.wait().map_err(text)?.code() == Some(5));
    ensure!(started.elapsed() < Duration::from_secs(5));
    // Ctrl-C also wakes a main thread blocked in `join`; its worker then stops.
    let mut joining = process::Command::new(&program).arg("--novus-child-join").spawn().map_err(text)?;
    thread::sleep(Duration::from_millis(200));
    let started = Instant::now();
    joining.kill().map_err(text)?;
    ensure!(joining.wait().map_err(text)?.code() == Some(5));
    ensure!(started.elapsed() < Duration::from_secs(5));
    // This child turns that off, polls for Ctrl-C itself, and would otherwise
    // run for ten seconds.
    let started = Instant::now();
    let mut polite = process::Command::new(&program).arg("--novus-child-break").spawn().map_err(text)?;
    thread::sleep(Duration::from_millis(200));
    ensure!(polite.try_wait().map_err(text)?.is_none());
    polite.kill().map_err(text)?;
    ensure!(polite.wait().map_err(text)?.code() == Some(21));
    ensure!(started.elapsed() < Duration::from_secs(5));
    polite.kill().map_err(text)?;
    let mut concurrent = Vec::new();
    for _ in 0..4 {
        concurrent.push(process::Command::new(&program)
            .arg("--novus-child-exit")
            .spawn()
            .map_err(text)?);
    }
    for child in concurrent.iter_mut().rev() {
        ensure!(child.wait().map_err(text)?.code() == Some(9));
    }
    let mut args = process::Command::new(&program)
        .arg("--novus-child")
        .args(["two words", "quote\"mark", "star*", "dollar$", "", "semi;colon", "two  spaces", "héllo", "star*n"])
        .stdout(process::Stdio::null())
        .spawn()
        .map_err(text)?;
    ensure!(args.wait().map_err(text)?.code() == Some(5));
    let stdout = "SYS:std-spawn-out.txt";
    let stderr = "SYS:std-spawn-err.txt";
    let status = process::Command::new(&program)
        .arg("--novus-child-stdio")
        .stdout(fs::File::create(stdout).map_err(text)?)
        .stderr(fs::File::create(stderr).map_err(text)?)
        .spawn()
        .map_err(text)?
        .wait()
        .map_err(text)?;
    ensure!(status.code() == Some(7));
    ensure!(fs::read(stdout).map_err(text)? == b"stdout");
    ensure!(fs::read(stderr).map_err(text)? == b"stderr");
    fs::remove_file(stdout).map_err(text)?;
    fs::remove_file(stderr).map_err(text)?;
    let stdin = "SYS:std-spawn-in.txt";
    fs::write(stdin, b"stdin").map_err(text)?;
    let status = process::Command::new(&program)
        .arg("--novus-child-stdin")
        .stdin(fs::File::open(stdin).map_err(text)?)
        .stdout(process::Stdio::null())
        .spawn()
        .map_err(text)?
        .wait()
        .map_err(text)?;
    fs::remove_file(stdin).map_err(text)?;
    ensure!(status.code() == Some(8));
    let cwd = Path::new("SYS:std-child-dir");
    fs::create_dir_all(cwd).map_err(text)?;
    let status = process::Command::new(&program)
        .arg("--novus-child-cwd")
        .current_dir(cwd)
        .spawn()
        .map_err(text)?
        .wait()
        .map_err(text)?;
    fs::remove_dir(cwd).map_err(text)?;
    ensure!(status.code() == Some(6));
    let cwd_program_dir = Path::new("RAM:std-child-program-dir");
    fs::create_dir_all(cwd_program_dir).map_err(text)?;
    let cwd_program = cwd_program_dir.join("stdcheck");
    fs::copy(&program, &cwd_program).map_err(text)?;
    let status = process::Command::new("stdcheck")
        .arg("--novus-child-exit")
        .current_dir(cwd_program_dir)
        .spawn()
        .map_err(text)?
        .wait()
        .map_err(text)?;
    fs::remove_file(cwd_program).map_err(text)?;
    fs::remove_dir(cwd_program_dir).map_err(text)?;
    ensure!(status.code() == Some(9));
    let status = process::Command::new(&program)
        .arg("--novus-child-exe")
        .arg(&program)
        .spawn()
        .map_err(text)?
        .wait()
        .map_err(text)?;
    ensure!(status.code() == Some(11));
    let missing = process::Command::new("SYS:novus-command-that-does-not-exist").spawn();
    ensure!(missing.is_err_and(|error| error.kind() == ErrorKind::NotFound));
    ensure!(process::Command::new("NOVUS_NO_VOLUME:missing").spawn().is_err());
    Ok(())
}

fn child_path_search() -> Check {
    let status = process::Command::new("std-path-child")
        .arg("--novus-child-path")
        .status()
        .map_err(text)?;
    ensure!(status.code() == Some(9));
    let missing = process::Command::new("novus-command-that-does-not-exist").status();
    ensure!(missing.is_err_and(|error| error.kind() == ErrorKind::NotFound));
    let worker = thread::spawn(|| {
        process::Command::new("std-path-child")
            .arg("--novus-child-path")
            .status()
            .map(|status| status.code())
    });
    ensure!(worker.join().is_ok_and(|result| result.is_ok_and(|code| code == Some(9))));
    if fs::metadata("C:Version").is_ok() {
        let status = process::Command::new("Version")
            .stdout(process::Stdio::null())
            .status()
            .map_err(text)?;
        ensure!(status.code() == Some(0));
        let with_env = process::Command::new("Version")
            .env("NOVUS_NATIVE_CHILD_TEST", "value")
            .stdout(process::Stdio::null())
            .status()
            .map_err(text)?;
        ensure!(with_env.code() == Some(0));
        println!("path: C: fallback");
    } else {
        println!("path: C:Version unavailable");
    }
    Ok(())
}

fn child_resident() -> Check {
    ensure!(!Path::new("novus-resident").exists());
    let status = process::Command::new("novus-resident").status().map_err(text)?;
    ensure!(status.code() == Some(9));
    let with_env = process::Command::new("novus-resident")
        .env("NOVUS_RESIDENT_CHILD_TEST", "value")
        .status()
        .map_err(text)?;
    ensure!(with_env.code() == Some(9));
    let internal = process::Command::new("Why")
        .stdout(process::Stdio::null())
        .status()
        .map_err(text)?;
    println!("resident: Why returned {internal}");
    Ok(())
}

fn child_output() -> Check {
    let temporary = env::temp_dir();
    let prefix = format!("novus-out-{:08x}-", process::id());
    let capture_dirs = || -> Result<usize, String> {
        Ok(fs::read_dir(&temporary).map_err(text)?
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
            .count())
    };
    let before = capture_dirs()?;
    let program = env::current_exe().map_err(text)?;
    let mut command = process::Command::new(&program);
    command.arg("--novus-child-stdio");
    for _ in 0..2 {
        let output = command.output().map_err(text)?;
        ensure!(output.status.code() == Some(7));
        ensure!(output.stdout == b"stdout" && output.stderr == b"stderr");
    }
    let output = process::Command::new(&program)
        .arg("--novus-child-stdio")
        .env("NOVUS_CHILD_TEST", "value")
        .output()
        .map_err(text)?;
    ensure!(output.status.code() == Some(7) && output.stdout == b"stdout" && output.stderr == b"stderr");
    let output = process::Command::new(&program)
        .arg("--novus-child-stdio")
        .stdout(process::Stdio::null())
        .output()
        .map_err(text)?;
    ensure!(output.status.code() == Some(7));
    ensure!(output.stdout.is_empty() && output.stderr == b"stderr");
    let output = process::Command::new(&program)
        .arg("--novus-child-stdin-eof")
        .stdin(process::Stdio::piped())
        .output()
        .map_err(text)?;
    ensure!(output.status.code() == Some(12));
    ensure!(output.stdout.is_empty() && output.stderr.is_empty());
    let output = process::Command::new(&program)
        .arg("--novus-child-stdin-eof")
        .env("NOVUS_CHILD_TEST", "value")
        .stdin(process::Stdio::piped())
        .output()
        .map_err(text)?;
    ensure!(output.status.code() == Some(12) && output.stdout.is_empty() && output.stderr.is_empty());
    let output = process::Command::new(&program)
        .arg("--novus-child-output-large")
        .stdout(process::Stdio::piped())
        .stderr(process::Stdio::piped())
        .output()
        .map_err(text)?;
    ensure!(output.status.code() == Some(13));
    ensure!(output.stdout.len() == 70_000 && output.stdout.iter().all(|byte| *byte == b'O'));
    ensure!(output.stderr.len() == 40_000 && output.stderr.iter().all(|byte| *byte == b'E'));
    let missing = process::Command::new("SYS:novus-output-program-does-not-exist").output();
    ensure!(missing.is_err_and(|error| error.kind() == ErrorKind::NotFound));
    ensure!(capture_dirs()? == before);
    Ok(())
}

fn pipe_handler_probe() -> Result<bool, String> {
    let path = format!("PIPE:novus-{:08x}", process::id());
    let (sender, receiver) = mpsc::channel();
    let (opened_sender, opened_receiver) = mpsc::channel();
    let reader = thread::spawn({
        let path = path.clone();
        move || -> Check {
            let mut stream = fs::OpenOptions::new().read(true).open(&path).map_err(|e| format!("reader open: {e}"))?;
            opened_sender.send(()).map_err(text)?;
            let mut first = [0];
            stream.read_exact(&mut first).map_err(|e| format!("reader first read: {e}"))?;
            sender.send(vec![first[0]]).map_err(text)?;
            let mut bytes = Vec::new();
            stream.read_to_end(&mut bytes).map_err(|e| format!("reader read: {e}"))?;
            sender.send(bytes).map_err(text)?;
            Ok(())
        }
    });
    let reader_opened_first = opened_receiver.recv_timeout(Duration::from_secs(1)).is_ok();
    let mut writer = fs::OpenOptions::new().write(true).create(true).truncate(true).open(&path).map_err(|e| format!("writer open: {e}"))?;
    writer.write_all(b"o").map_err(|e| format!("writer write: {e}"))?;
    writer.flush().map_err(|e| format!("writer flush: {e}"))?;
    let first = receiver.recv_timeout(Duration::from_secs(5)).map_err(text)?;
    ensure!(first == b"o");
    drop(writer);
    let bytes = receiver.recv_timeout(Duration::from_secs(5)).map_err(text)?;
    ensure!(bytes.is_empty());
    reader.join().map_err(|_| "pipe reader panicked")??;
    Ok(reader_opened_first)
}

fn pipe_std_check() -> Check {
    let (mut reader, mut writer) = std::io::pipe().map_err(text)?;
    let reader_copy = reader.try_clone().map_err(text)?;
    drop(reader_copy);
    let mut writer_copy = writer.try_clone().map_err(text)?;
    let (sender, receiver) = mpsc::channel();
    let task = thread::spawn(move || -> Check {
        let mut byte = [0];
        reader.read_exact(&mut byte).map_err(text)?;
        sender.send(vec![byte[0]]).map_err(text)?;
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).map_err(text)?;
        sender.send(rest).map_err(text)?;
        Ok(())
    });
    writer.write_all(b"a").map_err(text)?;
    ensure!(receiver.recv_timeout(Duration::from_secs(5)).map_err(text)? == b"a");
    drop(writer);
    ensure!(receiver.recv_timeout(Duration::from_millis(200)).is_err());
    writer_copy.write_all(b"bc").map_err(text)?;
    drop(writer_copy);
    ensure!(receiver.recv_timeout(Duration::from_secs(5)).map_err(text)? == b"bc");
    task.join().map_err(|_| "pipe reader panicked")??;

    let (mut reader, mut writer) = std::io::pipe().map_err(text)?;
    let task = thread::spawn(move || -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).map_err(text)?;
        Ok(bytes)
    });
    writer.write_all(&vec![b'P'; 70_000]).map_err(text)?;
    drop(writer);
    let bytes = task.join().map_err(|_| "large pipe reader panicked")??;
    ensure!(bytes.len() == 70_000 && bytes.iter().all(|byte| *byte == b'P'));

    let (mut child_reader, child_writer) = std::io::pipe().map_err(text)?;
    let mut command = process::Command::new(env::current_exe().map_err(text)?);
    command.arg("--novus-child-stdio").stdout(child_writer).stderr(process::Stdio::null());
    let mut child = command.spawn().map_err(text)?;
    drop(command);
    ensure!(child.wait().map_err(text)?.code() == Some(7));
    drop(child);
    let mut output = Vec::new();
    child_reader.read_to_end(&mut output).map_err(text)?;
    ensure!(output == b"stdout");

    let (child_input, mut parent_writer) = std::io::pipe().map_err(text)?;
    let mut command = process::Command::new(env::current_exe().map_err(text)?);
    command.arg("--novus-child-stdin").stdin(child_input).stdout(process::Stdio::null());
    let mut child = command.spawn().map_err(text)?;
    drop(command);
    parent_writer.write_all(b"stdin").map_err(text)?;
    drop(parent_writer);
    ensure!(child.wait().map_err(text)?.code() == Some(8));

    let output = process::Command::new(env::current_exe().map_err(text)?)
        .arg("--novus-child-output-large")
        .stdout(process::Stdio::piped())
        .stderr(process::Stdio::piped())
        .spawn()
        .map_err(text)?
        .wait_with_output()
        .map_err(text)?;
    ensure!(output.status.code() == Some(13));
    ensure!(output.stdout.len() == 70_000 && output.stdout.iter().all(|byte| *byte == b'O'));
    ensure!(output.stderr.len() == 40_000 && output.stderr.iter().all(|byte| *byte == b'E'));

    let mut child = process::Command::new(env::current_exe().map_err(text)?)
        .arg("--novus-child-stdin")
        .stdin(process::Stdio::piped())
        .stdout(process::Stdio::null())
        .spawn()
        .map_err(text)?;
    child.stdin.take().ok_or("missing piped child stdin")?.write_all(b"stdin").map_err(text)?;
    ensure!(child.wait().map_err(text)?.code() == Some(8));

    Ok(())
}

fn spawn_detached() -> Check {
    let _ = fs::remove_file(SPAWN_MARKER);
    let child = process::Command::new(env::current_exe().map_err(text)?)
        .arg("--novus-child-detached")
        .spawn()
        .map_err(text)?;
    drop(child);
    Ok(())
}

// NP_ExitCode receives d0=return code and d1=NP_ExitData, unlike Rust's stack ABI.
std::arch::global_asm!(
    ".globl novus_np_exit_probe\nnovus_np_exit_probe:\nmove.l %d1,-(%sp)\nmove.l %d0,-(%sp)\njsr novus_np_exit_probe_done\nadda.l #8,%sp\nrts"
);

unsafe extern "C" {
    fn novus_np_exit_probe();
}

#[unsafe(no_mangle)]
extern "C" fn novus_np_exit_probe_done(code: i32, data: *const AtomicI32) -> i32 {
    // Keep the parent from unloading this callback until DOS removes the child.
    unsafe { exec::Forbid(amiga::sys::exec_base()) };
    // SAFETY: the parent keeps this allocation alive until the child exits.
    unsafe { (*data).store(code, Ordering::Release) };
    code
}

extern "C" fn np_exit_probe_child() -> i32 {
    // NP_Entry runs on a DOS process without Rust startup or TLS ownership.
    let mut previous = Instant::now();
    for _ in 0..16 {
        let current = Instant::now();
        if current < previous {
            return 8;
        }
        previous = current;
    }
    let mutex = Mutex::new(());
    let condition = Condvar::new();
    let guard = mutex.lock().unwrap();
    let start = Instant::now();
    let (_guard, result) = condition.wait_timeout(guard, Duration::from_millis(60)).unwrap();
    if !result.timed_out() || start.elapsed() < Duration::from_millis(40) {
        return 7;
    }
    9
}

fn np_exit_probe() -> Check {
    let dos = Dos::startup().ok_or("dos.library unavailable")?;
    let result = Box::new(AtomicI32::new(-1));
    let tags = [
        t::TagItem { ti_Tag: t::NP_Entry, ti_Data: np_exit_probe_child as *const () as u32 },
        t::TagItem { ti_Tag: t::NP_ExitCode, ti_Data: novus_np_exit_probe as *const () as u32 },
        t::TagItem { ti_Tag: t::NP_ExitData, ti_Data: (&*result as *const AtomicI32) as u32 },
        t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
    ];
    let child = unsafe { dos::CreateNewProcTagList(dos.raw(), tags.as_ptr()) };
    if child.is_null() {
        return Err(format!("CreateNewProc failed: {}", unsafe { dos::IoErr(dos.raw()) }));
    }
    // The callback runs as child exits; keep its code and data loaded until then.
    while result.load(Ordering::Acquire) == -1 {
        thread::sleep(Duration::from_millis(20));
    }
    let code = result.load(Ordering::Acquire);
    if code != 9 {
        return Err(format!("NP_Entry returned {code} (7=timed wait, 8=clock)"));
    }
    Ok(())
}

fn np_seg_probe() -> Check {
    let dos = Dos::startup().ok_or("dos.library unavailable")?;
    let program = env::current_exe().map_err(text)?;
    let program = std::ffi::CString::new(program.to_string_lossy().as_bytes()).map_err(text)?;
    let args = c"--novus-child-exit\n";
    let segment = unsafe { dos::LoadSeg(dos.raw(), program.as_ptr().cast()) };
    if segment.is_null() {
        return Err(format!("LoadSeg failed: {}", unsafe { dos::IoErr(dos.raw()) }));
    }
    let result = Box::new(AtomicI32::new(-1));
    let tags = [
        t::TagItem { ti_Tag: t::NP_Seglist, ti_Data: segment.0 as u32 },
        t::TagItem { ti_Tag: t::NP_FreeSeglist, ti_Data: 1 },
        t::TagItem { ti_Tag: t::NP_Cli, ti_Data: 1 },
        t::TagItem { ti_Tag: t::NP_StackSize, ti_Data: 65_536 },
        t::TagItem { ti_Tag: t::NP_Arguments, ti_Data: args.as_ptr() as u32 },
        t::TagItem { ti_Tag: t::NP_ExitCode, ti_Data: novus_np_exit_probe as *const () as u32 },
        t::TagItem { ti_Tag: t::NP_ExitData, ti_Data: (&*result as *const AtomicI32) as u32 },
        t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
    ];
    let child = unsafe { dos::CreateNewProcTagList(dos.raw(), tags.as_ptr()) };
    if child.is_null() {
        unsafe { dos::UnLoadSeg(dos.raw(), segment) };
        return Err(format!("CreateNewProc failed: {}", unsafe { dos::IoErr(dos.raw()) }));
    }
    while result.load(Ordering::Acquire) == -1 {
        thread::sleep(Duration::from_millis(20));
    }
    ensure!(result.load(Ordering::Acquire) == 9);
    Ok(())
}

fn instant_clock_correction() -> Check {
    let base = amiga::sys::exec_base();
    let port = unsafe { exec::CreateMsgPort(base) };
    if port.is_null() {
        return Err("timer reply port unavailable".into());
    }
    let request = unsafe { exec::CreateIORequest(base, port, std::mem::size_of::<t::TimeRequest>() as u32) }
        .cast::<t::TimeRequest>();
    if request.is_null() {
        unsafe { exec::DeleteMsgPort(base, port) };
        return Err("timer request unavailable".into());
    }
    let opened = unsafe { exec::OpenDevice(base, timer::NAME.as_ptr().cast(), t::UNIT_MICROHZ, request.cast(), 0) };
    if opened != 0 {
        unsafe {
            exec::DeleteIORequest(base, request.cast());
            exec::DeleteMsgPort(base, port);
        }
        return Err(format!("timer.device open error {opened}"));
    }

    let result = (|| -> Check {
        unsafe { (*request).tr_node.io_Command = t::TR_GETSYSTIME as u16 };
        ensure!(unsafe { exec::DoIO(base, request.cast()) } == 0);
        let saved = unsafe { (*request).tr_time };
        let forward = saved.tv_secs.checked_add(3_600).ok_or("clock range exceeded")?;
        let timer_base = unsafe { (*request).tr_node.io_Device };
        let mut eclock_before = t::EClockVal { ev_hi: 0, ev_lo: 0 };
        let frequency = unsafe { timer::ReadEClock(timer_base, &mut eclock_before) };
        ensure!(frequency > 0);
        let before = Instant::now();
        unsafe {
            (*request).tr_time.tv_secs = forward;
            (*request).tr_node.io_Command = t::TR_SETSYSTIME as u16;
        }
        let set = unsafe { exec::DoIO(base, request.cast()) };
        let test = (|| -> Check {
            ensure!(set == 0);
            unsafe { (*request).tr_node.io_Command = t::TR_GETSYSTIME as u16 };
            ensure!(unsafe { exec::DoIO(base, request.cast()) } == 0);
            ensure!(unsafe { (*request).tr_time.tv_secs } >= forward);
            let mut eclock_after = t::EClockVal { ev_hi: 0, ev_lo: 0 };
            ensure!(unsafe { timer::ReadEClock(timer_base, &mut eclock_after) } == frequency);
            let start_ticks = (u64::from(eclock_before.ev_hi) << 32) | u64::from(eclock_before.ev_lo);
            let end_ticks = (u64::from(eclock_after.ev_hi) << 32) | u64::from(eclock_after.ev_lo);
            let elapsed_ticks = end_ticks.wrapping_sub(start_ticks);
            println!("eclock frequency={frequency} elapsed_ticks={elapsed_ticks}");
            ensure!(elapsed_ticks < u64::from(frequency) * 5);
            ensure!(Instant::now().duration_since(before) < Duration::from_secs(5));
            Ok(())
        })();
        unsafe {
            (*request).tr_time = saved;
            (*request).tr_node.io_Command = t::TR_SETSYSTIME as u16;
        }
        let restore = unsafe { exec::DoIO(base, request.cast()) };
        ensure!(restore == 0);
        test
    })();

    unsafe {
        exec::CloseDevice(base, request.cast());
        exec::DeleteIORequest(base, request.cast());
        exec::DeleteMsgPort(base, port);
    }
    result
}

fn network() -> Result<&'static str, String> {
    for result in [
        TcpListener::bind("[::1]:0").map(|_| ()),
        UdpSocket::bind("[::1]:0").map(|_| ()),
        TcpStream::connect("[::1]:1").map(|_| ()),
    ] {
        let error = result.err().ok_or("IPv6 unexpectedly available")?;
        ensure!(error.kind() == ErrorKind::Unsupported);
        ensure!(error.to_string().contains("IPv6"));
    }
    println!("network: opening stack");
    if Library::open(c"bsdsocket.library", 3).is_none() {
        ensure!(std::net::hostname().err().map(|e| e.kind()) == Some(ErrorKind::Unsupported));
        ensure!(TcpListener::bind("127.0.0.1:0").err().map(|e| e.kind()) == Some(ErrorKind::Unsupported));
        ensure!(UdpSocket::bind("127.0.0.1:0").err().map(|e| e.kind()) == Some(ErrorKind::Unsupported));
        return Ok("absent");
    }

    println!("network: hostname");
    ensure!(!std::net::hostname().map_err(|e| format!("hostname: {e}"))?.as_encoded_bytes().is_empty());
    println!("network: resolving localhost");
    ensure!(("localhost", 80).to_socket_addrs().map_err(|e| format!("DNS: {e}"))?.any(|addr| addr.ip().is_loopback()));
    println!("network: binding TCP");
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("TCP bind: {e}"))?;
    let address = listener.local_addr().map_err(|e| format!("TCP local addr: {e}"))?;
    listener.set_nonblocking(true).map_err(text)?;
    ensure!(listener.accept().err().map(|e| e.kind()) == Some(ErrorKind::WouldBlock));
    listener.set_nonblocking(false).map_err(text)?;
    println!("network: connecting TCP");
    let client_stream = TcpStream::connect_timeout(&address, Duration::from_secs(3)).map_err(|e| format!("TCP connect: {e}"))?;
    ensure!(client_stream.peer_addr().map_err(text)? == address);
    client_stream.set_nodelay(true).map_err(text)?;
    ensure!(client_stream.nodelay().map_err(text)?);
    match client_stream.set_linger(Some(Duration::from_secs(1))) {
        Ok(()) => {
            ensure!(client_stream.linger().map_err(text)? == Some(Duration::from_secs(1)));
            client_stream.set_linger(None).map_err(text)?;
            ensure!(client_stream.linger().map_err(text)?.is_none());
        }
        Err(error) if error.kind() == ErrorKind::Unsupported => {}
        Err(error) => return Err(format!("linger: {error}")),
    }
    println!("network: accepting TCP");
    let (mut stream, _) = listener.accept().map_err(|e| format!("TCP accept: {e}"))?;
    ensure!(stream.local_addr().map_err(text)? == address);
    let client = thread::spawn(move || -> Check {
        let mut stream = client_stream;
        stream.set_read_timeout(Some(Duration::from_secs(3))).map_err(text)?;
        ensure!(stream.write_vectored(&[IoSlice::new(&[]), IoSlice::new(b"ping")]).map_err(text)? == 4);
        let mut reply = [0; 4];
        stream.read_exact(&mut reply).map_err(text)?;
        ensure!(reply == *b"pong");
        stream.write_all(b"more").map_err(text)?;
        Ok(())
    });
    stream.set_read_timeout(Some(Duration::from_secs(3))).map_err(text)?;
    let mut request = [0; 4];
    let peeked = stream.peek(&mut request).map_err(text)?;
    ensure!(peeked > 0 && &request[..peeked] == &b"ping"[..peeked]);
    stream.read_exact(&mut request).map_err(text)?;
    ensure!(request == *b"ping");
    stream.write_all(b"pong").map_err(text)?;
    let mut more = [0; 4];
    let mut empty = [];
    let read = stream.read_vectored(&mut [IoSliceMut::new(&mut empty), IoSliceMut::new(&mut more)]).map_err(text)?;
    ensure!(read > 0);
    stream.read_exact(&mut more[read..]).map_err(text)?;
    ensure!(more == *b"more");
    client.join().map_err(|_| "network worker panicked")??;

    let second = TcpStream::connect(address).map_err(|e| format!("TCP blocking connect: {e}"))?;
    let (accepted, _) = listener.accept().map_err(text)?;
    ensure!(second.peer_addr().map_err(text)? == address);
    second.shutdown(std::net::Shutdown::Write).map_err(text)?;
    let write_error = (&second).write(b"after shutdown").err().ok_or("write succeeded after shutdown")?;
    if write_error.kind() != ErrorKind::BrokenPipe {
        return Err(format!("write after shutdown: {write_error} ({:?})", write_error.kind()));
    }
    drop(second);
    drop(accepted);

    println!("network: UDP");
    let receiver = UdpSocket::bind("127.0.0.1:0").map_err(text)?;
    receiver.set_read_timeout(Some(Duration::from_secs(3))).map_err(text)?;
    ensure!(receiver.read_timeout().map_err(text)? == Some(Duration::from_secs(3)));
    let sender = UdpSocket::bind("127.0.0.1:0").map_err(text)?;
    sender.set_broadcast(true).map_err(text)?;
    ensure!(sender.broadcast().map_err(text)?);
    sender.send_to(b"udp", receiver.local_addr().map_err(text)?).map_err(text)?;
    let mut packet = [0; 16];
    let (peeked, _) = receiver.peek_from(&mut packet).map_err(text)?;
    ensure!(peeked == 3 && &packet[..peeked] == b"udp");
    let (length, from) = receiver.recv_from(&mut packet).map_err(text)?;
    ensure!(length == 3 && &packet[..length] == b"udp" && from == sender.local_addr().map_err(text)?);
    receiver.set_nonblocking(true).map_err(text)?;
    ensure!(receiver.recv_from(&mut packet).err().map(|e| e.kind()) == Some(ErrorKind::WouldBlock));
    receiver.set_nonblocking(false).map_err(text)?;
    sender.connect(receiver.local_addr().map_err(text)?).map_err(text)?;
    ensure!(sender.peer_addr().map_err(text)? == receiver.local_addr().map_err(text)?);
    ensure!(sender.send(b"connected").map_err(text)? == 9);
    let (length, from) = receiver.recv_from(&mut packet).map_err(text)?;
    ensure!(length == 9 && &packet[..length] == b"connected" && from == sender.local_addr().map_err(text)?);
    receiver.send_to(b"reply", sender.local_addr().map_err(text)?).map_err(text)?;
    ensure!(sender.recv(&mut packet).map_err(text)? == 5 && &packet[..5] == b"reply");
    Ok("present")
}

fn network_peer(destination: &str) -> Check {
    let host: std::net::Ipv4Addr = destination.parse().map_err(text)?;
    let timeout = Duration::from_secs(10);
    let mut tcp = TcpStream::connect_timeout(&SocketAddr::new(host.into(), 22), timeout)
        .map_err(|error| format!("SSH TCP connect: {error}"))?;
    tcp.set_read_timeout(Some(timeout)).map_err(text)?;
    let mut banner = [0; 7];
    tcp.read_exact(&mut banner).map_err(|error| format!("SSH TCP read: {error}"))?;
    ensure!(banner == *b"SSH-2.0");

    let udp_peer = SocketAddr::new(host.into(), 53);
    let udp = UdpSocket::bind("0.0.0.0:0").map_err(text)?;
    udp.set_read_timeout(Some(timeout)).map_err(text)?;
    // DNS A query for example.com, transaction ID 0x4e56.
    let query = b"\x4e\x56\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x03com\x00\x00\x01\x00\x01";
    udp.send_to(query, udp_peer).map_err(|error| format!("DNS UDP send: {error}"))?;
    let mut packet = [0; 512];
    let (size, sender) = udp.recv_from(&mut packet).map_err(|error| format!("DNS UDP receive: {error}"))?;
    ensure!(sender == udp_peer && size >= 12 && packet[0..2] == query[0..2]);
    ensure!(packet[2] & 0x80 != 0 && packet[3] & 0x0f == 0);
    Ok(())
}

fn filesystem() -> Check {
    println!("fs: terminal");
    ensure!(!fs::File::open("NIL:").map_err(text)?.is_terminal());
    ensure!(std::io::stdin().is_terminal() == std::io::stdin().lock().is_terminal());
    ensure!(std::io::stdout().is_terminal() == std::io::stdout().lock().is_terminal());
    ensure!(std::io::stderr().is_terminal() == std::io::stderr().lock().is_terminal());
    match std::io::pipe() {
        Ok((reader, writer)) => { drop(writer); drop(reader); }
        Err(error) => ensure!(error.kind() == ErrorKind::NotFound),
    }
    for (code, kind) in [
        (105, ErrorKind::ResourceBusy),
        (114, ErrorKind::InvalidInput),
        (115, ErrorKind::InvalidInput),
        (116, ErrorKind::InvalidInput),
        (117, ErrorKind::InvalidInput),
        (118, ErrorKind::InvalidInput),
        (119, ErrorKind::InvalidInput),
        (120, ErrorKind::InvalidInput),
        (122, ErrorKind::InvalidData),
        (201, ErrorKind::NotFound),
        (206, ErrorKind::InvalidFilename),
        (211, ErrorKind::InvalidInput),
        (213, ErrorKind::InvalidData),
        (217, ErrorKind::FilesystemLoop),
        (220, ErrorKind::InvalidInput),
        (225, ErrorKind::InvalidData),
        (235, ErrorKind::InvalidData),
        (240, ErrorKind::InvalidInput),
        (243, ErrorKind::InvalidInput),
        (304, ErrorKind::Interrupted),
        (305, ErrorKind::PermissionDenied),
    ] {
        ensure!(std::io::Error::from_raw_os_error(code).kind() == kind);
    }
    ensure!(std::io::Error::from_raw_os_error(304).is_interrupted());
    ensure!(!std::io::Error::from_raw_os_error(305).is_interrupted());
    let root = Path::new("SYS:").join("stdtest");
    let file = root.join("data.txt");
    let _ = fs::remove_dir_all(&root);

    println!("fs: create");
    fs::create_dir_all(root.join("nested/deep")).map_err(text)?;
    println!("fs: write");
    fs::write(&file, b"hello").map_err(text)?;
    ensure!(fs::read(&file).map_err(text)? == b"hello");

    use std::os::amigaos::ffi::{OsStrExt, OsStringExt};
    ensure!(std::ffi::OsStr::from_bytes(b"raw-\xe9.txt").as_bytes() == b"raw-\xe9.txt");
    let raw_name = std::ffi::OsString::from_vec(b"raw-\xe9.txt".to_vec());
    ensure!(raw_name.to_str().is_none());
    ensure!(raw_name.as_os_str().as_bytes() == b"raw-\xe9.txt");
    let raw_file = root.join(&raw_name);
    fs::write(&raw_file, b"raw name").map_err(text)?;
    ensure!(fs::read(&raw_file).map_err(text)? == b"raw name");
    fs::remove_file(raw_file).map_err(text)?;
    ensure!(raw_name.into_vec() == b"raw-\xe9.txt");

    println!("fs: directory handle");
    let wrong_type = fs::Dir::open(&file).err().ok_or("Dir::open accepted a file")?;
    ensure!(wrong_type.kind() == ErrorKind::NotADirectory);
    let dir = fs::Dir::open(&root).map_err(text)?;
    ensure!(dir.self_metadata().map_err(text)?.is_dir());
    let mut read_options = fs::OpenOptions::new();
    read_options.read(true);
    ensure!(fs::Dir::open_with(&root, &read_options).map_err(text)?.self_metadata().map_err(text)?.is_dir());
    let write_dir = fs::Dir::open_with(&root, fs::OpenOptions::new().write(true))
        .err().ok_or("directory write mode unexpectedly succeeded")?;
    ensure!(write_dir.kind() == ErrorKind::Unsupported);
    ensure!(fs::Dir::open_for_traversal(&root).map_err(text)?.self_metadata().map_err(text)?.is_dir());
    let clone = dir.try_clone().map_err(text)?;
    drop(dir);
    let mut contents = String::new();
    clone.open_file("data.txt").map_err(text)?.read_to_string(&mut contents).map_err(text)?;
    ensure!(contents == "hello");
    ensure!(clone.open_file_with("data.txt", &read_options).map_err(text)?.metadata().map_err(text)?.is_file());
    ensure!(clone.metadata("data.txt").map_err(text)?.is_file());
    ensure!(clone.symlink_metadata("data.txt").map_err(text)?.is_file());
    let cwd = env::current_dir().map_err(text)?;
    ensure!(clone.open_file("missing.txt").err().map(|error| error.kind()) == Some(ErrorKind::NotFound));
    ensure!(env::current_dir().map_err(text)? == cwd);
    let worker_dir = clone.try_clone().map_err(text)?;
    thread::spawn(move || -> Check {
        ensure!(worker_dir.open_file("data.txt").map_err(text)?.metadata().map_err(text)?.is_file());
        Ok(())
    }).join().map_err(|_| "directory worker panicked".to_owned())??;
    clone.create_dir("dirfd").map_err(text)?;
    let child = clone.open_dir("dirfd").map_err(text)?;
    ensure!(child.self_metadata().map_err(text)?.is_dir());
    ensure!(clone.open_dir_with("dirfd", &read_options).map_err(text)?.self_metadata().map_err(text)?.is_dir());
    let mut write_options = fs::OpenOptions::new();
    write_options.write(true).create(true);
    let mut temporary = child.open_file_with("temp.txt", &write_options).map_err(text)?;
    temporary.write_all(b"relative").map_err(text)?;
    drop(temporary);
    child.rename("temp.txt", &clone, "relative.txt").map_err(text)?;
    ensure!(fs::read(root.join("relative.txt")).map_err(text)? == b"relative");
    clone.remove_file("relative.txt").map_err(text)?;
    drop(child);
    clone.remove_dir("dirfd").map_err(text)?;
    drop(clone);

    let buffered = root.join("buffered.txt");
    let mut writer = std::io::BufWriter::with_capacity(3, fs::File::create(&buffered).map_err(text)?);
    writer.write_all(b"alpha\nbeta\n").map_err(text)?;
    writer.flush().map_err(text)?;
    drop(writer);
    let mut reader = std::io::BufReader::with_capacity(2, fs::File::open(&buffered).map_err(text)?);
    let mut line = String::new();
    ensure!(reader.read_line(&mut line).map_err(text)? == 6 && line == "alpha\n");
    line.clear();
    ensure!(reader.read_line(&mut line).map_err(text)? == 5 && line == "beta\n");
    ensure!(reader.read_line(&mut line).map_err(text)? == 0);
    drop(reader);

    let copied = root.join("copied.txt");
    let source = fs::File::open(&buffered).map_err(text)?;
    let mut source = source.take(6).chain(std::io::Cursor::new(b"gamma\n"));
    let mut destination = fs::File::create(&copied).map_err(text)?;
    ensure!(std::io::copy(&mut source, &mut destination).map_err(text)? == 12);
    drop(source);
    drop(destination);
    ensure!(fs::read(&copied).map_err(text)? == b"alpha\ngamma\n");
    fs::remove_file(&copied).map_err(text)?;
    fs::remove_file(&buffered).map_err(text)?;

    println!("fs: append");
    ensure!(fs::read(&file).map_err(text)? == b"hello");
    let mut appender = fs::OpenOptions::new().read(true).append(true).open(&file).map_err(text)?;
    appender.seek(SeekFrom::Start(0)).map_err(text)?;
    appender.write_all(b" wor").map_err(text)?;
    ensure!(appender.stream_position().map_err(text)? == 9);
    // Clones share the handle: four threads appending cannot split a record.
    let workers: Vec<_> = (0..4u8)
        .map(|id| {
            let mut clone = appender.try_clone().map_err(text)?;
            Ok(thread::spawn(move || (0..16).try_for_each(|_| clone.write_all(&[b'a' + id; 8]))))
        })
        .collect::<Result<_, String>>()?;
    for worker in workers {
        worker.join().map_err(|_| "append worker panicked")?.map_err(text)?;
    }
    drop(appender);
    let appended = fs::read(&file).map_err(text)?;
    ensure!(appended.len() == 9 + 4 * 16 * 8 && appended.starts_with(b"hello wor"));
    ensure!(appended[9..].chunks(8).all(|record| record.iter().all(|&byte| byte == record[0])));
    let mut log = fs::OpenOptions::new().append(true).create(true).open(root.join("append-new.txt")).map_err(text)?;
    log.write_all(b"one\n").map_err(text)?;
    drop(log);
    let mut log = fs::OpenOptions::new().append(true).create(true).open(root.join("append-new.txt")).map_err(text)?;
    log.write_all(b"two\n").map_err(text)?;
    drop(log);
    ensure!(fs::read(root.join("append-new.txt")).map_err(text)? == b"one\ntwo\n");
    fs::remove_file(root.join("append-new.txt")).map_err(text)?;
    fs::write(&file, b"hello world").map_err(text)?;

    println!("fs: readonly preserves delete protection");
    let protected = root.join("protected.txt");
    fs::write(&protected, b"protected").map_err(text)?;
    let canonical = fs::canonicalize(&protected).map_err(text)?;
    let native = std::ffi::CString::new(canonical.to_string_lossy().as_bytes()).map_err(text)?;
    let dos = Dos::open(0).ok_or("cannot open dos.library")?;
    ensure!(fs::metadata(&protected).map_err(text)?.is_file());
    let original_mask = unsafe {
        let lock = dos::Lock(dos.raw(), native.as_ptr().cast(), t::SHARED_LOCK);
        if lock.is_null() {
            return Err(format!("raw DOS Lock failed: {} (path {})", dos::IoErr(dos.raw()), protected.display()));
        }
        let mut info = std::mem::MaybeUninit::<t::FileInfoBlock>::zeroed();
        let examined = dos::Examine(dos.raw(), lock, info.as_mut_ptr());
        dos::UnLock(dos.raw(), lock);
        ensure!(examined != 0);
        info.assume_init().fib_Protection
    };
    let protection = (|| -> Check {
        ensure!(unsafe { dos::SetProtection(dos.raw(), native.as_ptr().cast(), original_mask | 1) } != 0);
        let original = fs::metadata(&protected).map_err(text)?.permissions();
        ensure!(!original.readonly());
        let mut changed = original.clone();
        changed.set_readonly(true);
        fs::set_permissions(&protected, changed).map_err(text)?;
        let mut changed = fs::metadata(&protected).map_err(text)?.permissions();
        ensure!(changed.readonly());
        changed.set_readonly(false);
        fs::set_permissions(&protected, changed).map_err(text)?;
        ensure!(fs::metadata(&protected).map_err(text)?.permissions() == original);
        Ok(())
    })();
    let restored = unsafe { dos::SetProtection(dos.raw(), native.as_ptr().cast(), original_mask) };
    let restore_error = (restored == 0).then(|| unsafe { dos::IoErr(dos.raw()) });
    let removed = fs::remove_file(&protected);
    if let Some(code) = restore_error {
        return Err(format!("cannot restore test file protection: DOS error {code}"));
    }
    removed.map_err(text)?;
    protection?;

    println!("fs: metadata and sync");
    let mut opened = fs::File::open(&file).map_err(text)?;
    let metadata = opened.metadata().map_err(text)?;
    ensure!(metadata.len() == 11);
    let access_error = metadata.accessed().err().ok_or("access time unexpectedly available")?;
    ensure!(access_error.kind() == ErrorKind::Unsupported && access_error.to_string().contains("access time"));
    let creation_error = metadata.created().err().ok_or("creation time unexpectedly available")?;
    ensure!(creation_error.kind() == ErrorKind::Unsupported && creation_error.to_string().contains("creation time"));
    ensure!(fs::symlink_metadata(&file).map_err(text)?.is_file());
    opened.sync_all().map_err(text)?;
    opened.sync_data().map_err(text)?;
    let times = fs::FileTimes::new().set_accessed(SystemTime::now());
    let file_times_error = opened.set_times(times).err().ok_or("file access-time update unexpectedly succeeded")?;
    ensure!(file_times_error.kind() == ErrorKind::Unsupported && file_times_error.to_string().contains("access time"));
    let path_times_error = fs::set_times(&file, times).err().ok_or("path access-time update unexpectedly succeeded")?;
    ensure!(path_times_error.kind() == ErrorKind::Unsupported && path_times_error.to_string().contains("access time"));
    opened.seek(SeekFrom::Start(6)).map_err(text)?;
    let mut tail = String::new();
    opened.read_to_string(&mut tail).map_err(text)?;
    ensure!(tail == "world");
    ensure!(opened.write(b"x").is_err());
    let mut cloned = opened.try_clone().map_err(text)?;
    cloned.seek(SeekFrom::Start(0)).map_err(text)?;
    ensure!(opened.stream_position().map_err(text)? == 0);
    drop(opened);
    let mut complete = String::new();
    cloned.read_to_string(&mut complete).map_err(text)?;
    ensure!(complete == "hello world");
    drop(cloned);
    let resize_path = root.join("resize.txt");
    fs::write(&resize_path, b"abcdefgh").map_err(text)?;
    let resized = fs::OpenOptions::new().write(true).open(&resize_path).map_err(text)?;
    resized.set_len(3).map_err(text)?;
    ensure!(resized.metadata().map_err(text)?.len() == 3);
    resized.set_len(6).map_err(text)?;
    ensure!(resized.metadata().map_err(text)?.len() == 6);
    drop(resized);
    fs::remove_file(&resize_path).map_err(text)?;
    let modified = UNIX_EPOCH + Duration::from_secs(AMIGA_EPOCH_SECONDS + 123_456);
    fs::set_times(&file, fs::FileTimes::new().set_modified(modified)).map_err(text)?;
    ensure!(fs::metadata(&file).map_err(text)?.modified().map_err(text)? == modified);

    println!("fs: locks");
    let mut first = fs::OpenOptions::new().read(true).write(true).open(&file).map_err(|e| format!("first open: {e}"))?;
    let second = fs::OpenOptions::new().read(true).write(true).open(&file).map_err(|e| format!("second open: {e}"))?;
    first.lock().map_err(|e| format!("exclusive lock: {e}"))?;
    ensure!(matches!(second.try_lock(), Err(fs::TryLockError::WouldBlock)));
    first.unlock().map_err(|e| format!("exclusive unlock: {e}"))?;
    second.lock_shared().map_err(|e| format!("shared lock: {e}"))?;
    ensure!(matches!(first.try_lock(), Err(fs::TryLockError::WouldBlock)));
    second.unlock().map_err(|e| format!("shared unlock: {e}"))?;
    first.flush().map_err(|e| format!("flush: {e}"))?;
    drop(first);
    drop(second);

    println!("fs: directory");
    ensure!(fs::metadata(&root).map_err(text)?.is_dir());
    ensure!(fs::metadata(&file).map_err(text)?.is_file());
    let mut names: Vec<String> = fs::read_dir(&root)
        .map_err(text)?
        .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()
        .map_err(text)?;
    names.sort();
    ensure!(names == ["data.txt", "nested"]);

    println!("fs: paths");
    ensure!(Path::new("SYS:").is_absolute());
    ensure!(Path::new(":").is_absolute());
    ensure!(Path::new(":stdtest/data.txt").is_absolute());
    ensure!(Path::new(":stdtest/data.txt").parent() == Some(Path::new(":stdtest")));
    ensure!(Path::new("SYS:Tools").is_absolute());
    ensure!(Path::new("SYS:Tools").parent() == Some(Path::new("SYS:")));
    ensure!(Path::new("SYS:Tools/Info").parent() == Some(Path::new("SYS:Tools")));
    ensure!(Path::new("SYS:Tools").file_name() == Some(std::ffi::OsStr::new("Tools")));
    ensure!(Path::new("SYS:Tools").strip_prefix("SYS:").map_err(text)? == Path::new("Tools"));
    let mut joined = std::path::PathBuf::from("SYS:");
    joined.push("Tools");
    ensure!(joined.is_absolute() && joined.file_name() == Some(std::ffi::OsStr::new("Tools")));
    ensure!(std::path::absolute("SYS:Tools").map_err(text)?.is_absolute());
    let start = env::current_dir().map_err(text)?;
    let executable = env::current_exe().map_err(text)?;
    let parent_file = root.join("nested/peer.txt");
    fs::write(&parent_file, b"parent").map_err(text)?;
    env::set_current_dir(root.join("nested/deep")).map_err(text)?;
    ensure!(executable.is_file());
    ensure!(fs::read(":stdtest/data.txt").map_err(text)? == b"hello world");
    ensure!(fs::read("../../data.txt").map_err(text)? == b"hello world");
    ensure!(fs::read("./../../data.txt").map_err(text)? == b"hello world");
    ensure!(fs::read("/peer.txt").map_err(|error| format!("direct parent: {error}"))? == b"parent");
    let mut pushed_parent = root.join("nested/deep");
    pushed_parent.push("/peer.txt");
    ensure!(fs::read(&pushed_parent).map_err(|error| format!("pushed parent {pushed_parent:?}: {error}"))? == b"parent");
    let absolute_parent = std::path::absolute("/peer.txt").map_err(text)?;
    ensure!(fs::read(&absolute_parent).map_err(|error| format!("absolute parent {absolute_parent:?}: {error}"))? == b"parent");
    ensure!(fs::read("//data.txt").map_err(|error| format!("direct grandparent: {error}"))? == b"hello world");
    let mut pushed_grandparent = root.join("nested/deep");
    pushed_grandparent.push("//data.txt");
    ensure!(fs::read(&pushed_grandparent).map_err(|error| format!("pushed grandparent {pushed_grandparent:?}: {error}"))? == b"hello world");
    let absolute_grandparent = std::path::absolute("//data.txt").map_err(text)?;
    ensure!(fs::read(&absolute_grandparent).map_err(|error| format!("absolute grandparent {absolute_grandparent:?}: {error}"))? == b"hello world");
    env::set_current_dir(&start).map_err(text)?;
    fs::remove_file(parent_file).map_err(text)?;

    println!("fs: copy and rename");
    let copied = root.join("copy.txt");
    ensure!(fs::copy(&file, &copied).map_err(|e| format!("copy: {e}"))? == 11);
    ensure!(fs::copy(&file, &file).is_err());
    ensure!(fs::read(&file).map_err(text)? == b"hello world");
    let replaced = root.join("replaced.txt");
    fs::write(&replaced, b"old").map_err(|e| format!("write replacement: {e}"))?;
    let entries = fs::read_dir(&root).map_err(text)?.count();
    // An open destination is refused before anything changes.
    let holder = fs::File::open(&replaced).map_err(text)?;
    let busy = fs::rename(&copied, &replaced).err().ok_or("replaced an open file")?;
    ensure!(busy.kind() == ErrorKind::ResourceBusy);
    drop(holder);
    ensure!(fs::read(&replaced).map_err(text)? == b"old" && fs::read(&copied).map_err(text)? == b"hello world");
    fs::rename(&copied, &replaced).map_err(|e| format!("rename replacement: {e}"))?;
    ensure!(fs::read(&replaced).map_err(text)? == b"hello world");
    // Source gone, no backup left behind.
    ensure!(fs::read_dir(&root).map_err(text)?.count() == entries - 1);
    ensure!(!copied.exists());

    println!("fs: hard link");
    let linked = root.join("linked.txt");
    match fs::hard_link(&file, &linked) {
        Ok(()) => {
            println!("fs: hard link supported");
            ensure!(fs::read(&linked).map_err(text)? == b"hello world");
            ensure!(fs::copy(&file, &linked).is_err());
            ensure!(fs::read(&file).map_err(text)? == b"hello world");
            fs::remove_file(&linked).map_err(text)?;
            ensure!(fs::read(&file).map_err(text)? == b"hello world");
        }
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            println!("fs: hard link unsupported");
            ensure!(!linked.exists());
        }
        Err(error) => return Err(format!("hard link: {error}")),
    }
    let lock_probe = root.join("lock-probe.txt");
    fs::write(&lock_probe, b"x").map_err(text)?;
    let invalid_link = fs::hard_link(&lock_probe, root.join("bad\0link"))
        .err().ok_or("hard link accepted NUL in destination")?;
    ensure!(invalid_link.kind() == ErrorKind::InvalidInput);
    fs::remove_file(&lock_probe).map_err(|error| format!("failed hard link left source locked: {error}"))?;

    println!("fs: soft link");
    ensure!(fs::read_link(&file).err().map(|error| error.kind()) == Some(ErrorKind::InvalidInput));
    ensure!(fs::read_link(root.join("missing")).err().map(|error| error.kind()) == Some(ErrorKind::NotFound));
    let soft = root.join("soft.txt");
    #[allow(deprecated)]
    let soft_result = fs::soft_link(&file, &soft);
    match soft_result {
        Ok(()) => {
            println!("fs: soft link supported");
            ensure!(fs::symlink_metadata(&soft).map_err(text)?.file_type().is_symlink());
            let entry = fs::read_dir(&root).map_err(text)?
                .map(|entry| entry.map_err(text))
                .find_map(|entry| match entry {
                    Ok(entry) if entry.file_name() == "soft.txt" => Some(Ok(entry)),
                    Ok(_) => None,
                    Err(error) => Some(Err(error)),
                })
                .ok_or("soft link missing from directory")??;
            ensure!(entry.file_type().map_err(text)?.is_symlink());
            ensure!(entry.metadata().map_err(text)?.is_file());
            ensure!(fs::read_link(&soft).map_err(text)? == file);
            let permissions_error = fs::set_permissions_nofollow(&soft, fs::metadata(&file).map_err(text)?.permissions())
                .err().ok_or("symlink permission update unexpectedly succeeded")?;
            ensure!(permissions_error.kind() == ErrorKind::Unsupported && permissions_error.to_string().contains("symlink permissions"));
            let times_error = fs::set_times_nofollow(&soft, fs::FileTimes::new())
                .err().ok_or("symlink time update unexpectedly succeeded")?;
            ensure!(times_error.kind() == ErrorKind::Unsupported && times_error.to_string().contains("symlink times"));
            ensure!(fs::read(&soft).map_err(text)? == b"hello world");
            ensure!(fs::copy(&file, &soft).is_err());
            ensure!(fs::read(&file).map_err(text)? == b"hello world");
            fs::remove_file(&soft).map_err(text)?;
            let relative = root.join("relative-soft.txt");
            #[allow(deprecated)]
            fs::soft_link("data.txt", &relative).map_err(text)?;
            let target = fs::read_link(&relative).map_err(text)?;
            ensure!(target == Path::new("data.txt"));
            ensure!(fs::read(&relative).map_err(text)? == b"hello world");
            fs::remove_file(&relative).map_err(text)?;
            ensure!(fs::read(&file).map_err(text)? == b"hello world");
        }
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            println!("fs: soft link unsupported");
            ensure!(!soft.exists());
        }
        Err(error) => return Err(format!("soft link: {error}")),
    }

    let created = fs::OpenOptions::new().write(true).create_new(true).open(&file);
    ensure!(created.err().map(|error| error.kind()) == Some(ErrorKind::AlreadyExists));
    let new_file = root.join("new-file.txt");
    let entries_before = fs::read_dir(&root).map_err(text)?.count();
    let mut created = fs::OpenOptions::new().read(true).write(true).create_new(true).open(&new_file).map_err(text)?;
    ensure!(created.metadata().map_err(text)?.len() == 0);
    created.write_all(b"new").map_err(text)?;
    created.sync_all().map_err(text)?;
    drop(created);
    ensure!(fs::read(&new_file).map_err(text)? == b"new");
    // Exactly one name appears: the temporary used for the atomic rename is gone.
    ensure!(fs::read_dir(&root).map_err(text)?.count() == entries_before + 1);
    let again = fs::File::create_new(&new_file);
    ensure!(again.err().map(|error| error.kind()) == Some(ErrorKind::AlreadyExists));
    ensure!(fs::read(&new_file).map_err(text)? == b"new");
    // Eight threads race for one name; exactly one may create it.
    let contested = root.join("contested.txt");
    let winners: usize = (0..8)
        .map(|_| { let path = contested.clone(); std::thread::spawn(move || fs::File::create_new(path).is_ok()) })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|worker| worker.join().unwrap_or(false) as usize)
        .sum();
    ensure!(winners == 1);
    ensure!(fs::read_dir(&root).map_err(text)?.count() == entries_before + 2);
    let missing = fs::File::open(root.join("missing")).err().ok_or("missing file opened")?;
    ensure!(missing.kind() == ErrorKind::NotFound);
    ensure!(!missing.to_string().contains('\0'));

    println!("fs: cleanup");
    fs::remove_dir_all(&root).map_err(text)?;
    ensure!(!root.exists());
    Ok(())
}

fn time() -> Check {
    ensure!(thread::available_parallelism().map_err(text)?.get() == 1);
    let before_epoch = UNIX_EPOCH.checked_sub(Duration::from_secs(1)).ok_or("pre-epoch time unavailable")?;
    ensure!(UNIX_EPOCH.duration_since(before_epoch).map_err(text)? == Duration::from_secs(1));
    let start = Instant::now();
    let mut previous = start;
    for _ in 0..128 {
        let current = Instant::now();
        ensure!(current >= previous);
        previous = current;
    }
    thread::sleep(Duration::from_millis(100));
    ensure!(start.elapsed() >= Duration::from_millis(100));
    bare_task_sleep()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(text)?;
    ensure!(now.as_secs() >= AMIGA_EPOCH_SECONDS);
    if let Some(library) = Library::open(c"locale.library", 38) {
        // SAFETY: the locale remains valid until CloseLocale, before library closes.
        let current = unsafe { locale::OpenLocale(library.raw().cast(), std::ptr::null()) };
        if !current.is_null() {
            let offset = unsafe { (*current).loc_GMTOffset } as i64;
            unsafe { locale::CloseLocale(library.raw().cast(), current) };
            let dos = Dos::open(0).ok_or("cannot open dos.library")?;
            let mut before: t::DateStamp = unsafe { std::mem::zeroed() };
            let mut after: t::DateStamp = unsafe { std::mem::zeroed() };
            unsafe { dos::DateStamp(dos.raw(), &mut before) };
            let utc = SystemTime::now().duration_since(UNIX_EPOCH).map_err(text)?.as_secs() as i64;
            unsafe { dos::DateStamp(dos.raw(), &mut after) };
            let seconds = |date: &t::DateStamp| {
                AMIGA_EPOCH_SECONDS as i64 + i64::from(date.ds_Days) * 86_400
                    + i64::from(date.ds_Minute) * 60 + i64::from(date.ds_Tick) / 50 - offset * 60
            };
            ensure!(utc >= seconds(&before) && utc <= seconds(&after) + 1);
            println!("time: GMT offset {offset} minutes");
            println!("time: Unix {utc}");
        }
    }
    Ok(())
}

static BARE_SLEEP_RESULT: AtomicI32 = AtomicI32::new(0);
static BARE_WAIT_READY: AtomicI32 = AtomicI32::new(0);
static BARE_WAIT_MUTEX: Mutex<bool> = Mutex::new(false);
static BARE_WAIT_CONDVAR: Condvar = Condvar::new();
static mut BARE_TASK: std::mem::MaybeUninit<t::Task> = std::mem::MaybeUninit::zeroed();
static mut BARE_STACK: [u32; 4096] = [0; 4096];

extern "C" fn bare_sleep_task() {
    let spawned = thread::Builder::new().spawn(|| {
        env::current_exe().is_ok() && fs::metadata("RAM:").is_ok()
    }).is_ok_and(|worker| {
        worker.join().is_ok_and(|current_exe| current_exe)
    });
    let os_calls = env::var_os("NOVUS_BARE_ENV").as_deref() == Some(std::ffi::OsStr::new("seen"))
        && env::args_os().next().is_some_and(|name| !name.is_empty())
        && env::vars_os().any(|(name, value)| name == "NOVUS_BARE_ENV" && value == "seen")
        && env::current_dir().is_err_and(|error| error.kind() == ErrorKind::Unsupported)
        && env::temp_dir() == Path::new("RAM:")
        && fs::metadata("RAM:").is_err_and(|error| error.kind() == ErrorKind::Unsupported)
        && fs::File::open("RAM:missing").is_err_and(|error| error.kind() == ErrorKind::Unsupported)
        && fs::read_dir("RAM:").is_err_and(|error| error.kind() == ErrorKind::Unsupported)
        && std::io::stdin().read(&mut [0u8; 1]).is_err_and(|error| error.kind() == ErrorKind::Unsupported)
        && std::io::stdout().lock().write_all(b"bare task\n").is_err_and(|error| error.kind() == ErrorKind::Unsupported)
        && std::io::stderr().write_all(b"bare task\n").is_err_and(|error| error.kind() == ErrorKind::Unsupported)
        && !std::io::stdout().is_terminal()
        && process::Command::new("missing").spawn().is_err_and(|error| error.kind() == ErrorKind::Unsupported)
        && SystemTime::now().duration_since(UNIX_EPOCH).is_ok();
    let start = Instant::now();
    thread::sleep(Duration::from_millis(60));
    let slept = start.elapsed() >= Duration::from_millis(40);
    let guard = BARE_WAIT_MUTEX.lock().unwrap();
    let start = Instant::now();
    let (guard, timeout) =
        BARE_WAIT_CONDVAR.wait_timeout(guard, Duration::from_millis(60)).unwrap();
    let timed_out = timeout.timed_out() && start.elapsed() >= Duration::from_millis(40);
    BARE_WAIT_READY.store(1, Ordering::Release);
    let (guard, timeout) = BARE_WAIT_CONDVAR
        .wait_timeout_while(guard, Duration::from_millis(500), |ready| !*ready)
        .unwrap();
    BARE_SLEEP_RESULT.store(
        i32::from(spawned && os_calls && slept && timed_out && *guard && !timeout.timed_out()),
        Ordering::Release,
    );
}

fn bare_task_sleep() -> Check {
    const NAME: &std::ffi::CStr = c"NovusBareSleep";
    // SAFETY: the test owns this variable until the bare task has exited.
    unsafe { env::set_var("NOVUS_BARE_ENV", "seen") };
    BARE_SLEEP_RESULT.store(0, Ordering::Relaxed);
    BARE_WAIT_READY.store(0, Ordering::Relaxed);
    *BARE_WAIT_MUTEX.lock().unwrap() = false;
    let base = amiga::sys::exec_base();
    // SAFETY: static task and stack outlive the Exec task; empty MemEntry owns nothing.
    let task = unsafe {
        let task = (&raw mut BARE_TASK).cast::<t::Task>();
        std::ptr::write_bytes(task, 0, 1);
        (*task).tc_Node.ln_Type = t::NT_TASK as u8;
        (*task).tc_Node.ln_Name = NAME.as_ptr().cast_mut();
        let stack = (&raw mut BARE_STACK).cast::<u32>();
        let top = stack.add(4096).cast();
        (*task).tc_SPLower = stack.cast();
        (*task).tc_SPUpper = top;
        (*task).tc_SPReg = top;
        let memory = &raw mut (*task).tc_MemEntry;
        (*memory).lh_Head = (&raw mut (*memory).lh_Tail).cast();
        (*memory).lh_TailPred = (&raw mut (*memory).lh_Head).cast();
        exec::AddTask(
            base,
            task,
            bare_sleep_task as *const () as *mut _,
            std::ptr::null_mut(),
        )
    };
    ensure!(!task.is_null());
    while BARE_WAIT_READY.load(Ordering::Acquire) == 0
        && unsafe { exec::FindTask(base, NAME.as_ptr().cast()) }.cast() == task
    {
        thread::sleep(Duration::from_millis(20));
    }
    if BARE_WAIT_READY.load(Ordering::Acquire) != 0 {
        *BARE_WAIT_MUTEX.lock().unwrap() = true;
        BARE_WAIT_CONDVAR.notify_one();
    }
    // The task's finalizer runs after its result store; do not unload this Hunk before it exits.
    while unsafe { exec::FindTask(base, NAME.as_ptr().cast()) }.cast() == task {
        thread::sleep(Duration::from_millis(20));
    }
    // SAFETY: the bare task has exited and no longer reads this variable.
    unsafe { env::remove_var("NOVUS_BARE_ENV") };
    ensure!(BARE_SLEEP_RESULT.load(Ordering::Acquire) == 1);
    Ok(())
}

fn time_worker_first() -> Check {
    for _ in 0..40 {
        thread::spawn(|| {
            let start = Instant::now();
            ensure!(Instant::now() >= start);
            Ok(())
        })
        .join()
        .map_err(|_| "clock worker panicked".to_owned())??;
    }
    let start = Instant::now();
    ensure!(Instant::now() >= start);
    Ok(())
}

/// The typed library handles `amiga-sys` generates from the NDK, called
/// against the running system.
fn ndk_handles() -> Check {
    use amiga_sys::types as t;
    use amiga_sys::{Dos, Exec, Graphics, Intuition, Tags, Utility};
    use std::mem::size_of;
    use std::ptr::NonNull;
    let failed = |error: amiga_sys::OpenError| error.to_string();

    // Sizes the NDK headers fix: a wrong layout would corrupt every call.
    ensure!(size_of::<t::TagItem>() == 8 && size_of::<t::Node>() == 14);
    ensure!(size_of::<t::Library>() == 34 && size_of::<t::MsgPort>() == 34);
    ensure!(size_of::<t::FileInfoBlock>() == 260 && size_of::<t::DateStamp>() == 12);
    ensure!(size_of::<t::IntuiMessage>() == 52 && size_of::<t::InfoData>() == 36);
    ensure!(size_of::<t::BPTR>() == 4 && size_of::<Option<NonNull<t::Window>>>() == 4);

    // Opening, versions and levels.
    let dos = Dos::open(0).map_err(failed)?;
    ensure!(dos.version() >= 37);
    let error = Dos::open(999).err().ok_or("dos.library 999 opened")?;
    ensure!(error.to_string() == "cannot open dos.library version 999");
    let exec = Exec::open(37).map_err(failed)?;
    ensure!(exec.as_raw() == amiga_sys::exec_base());
    ensure!(exec.v39().is_some() == (exec.version() >= 39));
    let graphics = Graphics::open(37).map_err(failed)?;
    ensure!(graphics.v40().is_some() == (graphics.version() >= 40));
    let intuition = Intuition::open(37).map_err(failed)?;
    ensure!(intuition.v47().is_some() == (intuition.version() >= 47));
    if let Some(v39) = graphics.v39() {
        // VBeamPos is reviewed safe; a level reaches older vectors.
        ensure!(v39.VBeamPos() >= 0);
    }

    // A handle closes what it opened and nothing else.
    println!("ndk: ownership");
    // SAFETY: the base is open; lib_OpenCnt is read, not written.
    let open_count = || unsafe { (*dos.as_raw().cast::<t::Library>()).lib_OpenCnt };
    let before = open_count();
    let second = Dos::open(37).map_err(failed)?;
    ensure!(second.as_raw() == dos.as_raw() && open_count() == before + 1);
    drop(second);
    ensure!(open_count() == before);
    // SAFETY: `dos` keeps the base open while the borrowed handle is used.
    let borrowed = unsafe { Dos::from_raw(dos.as_raw()) };
    ensure!(borrowed.version() == dos.version());
    drop(borrowed);
    ensure!(open_count() == before);

    // Exec: reviewed methods are safe; the rest return checked pointers.
    println!("ndk: exec");
    {
        let memory = exec.AllocVec(64, t::MEMF_CLEAR).ok_or("AllocVec failed")?;
        ensure!(memory.len() == 64 && !memory.is_empty());
        // SAFETY: 64 cleared bytes were allocated.
        ensure!(unsafe { *memory.as_ptr().add(63) == 0 });
        exec.FreeVec(memory);
        ensure!(exec.AllocVec(0, t::MEMF_ANY).is_none());
        ensure!(exec.AllocVec(0x7fff_0000, t::MEMF_ANY).is_none());
        // Dropping frees: the same request keeps succeeding.
        for _ in 0..64 {
            ensure!(exec.AllocVec(256 * 1024, t::MEMF_ANY).is_some());
        }
        // SAFETY: the raw FreeVec below frees the allocation once.
        let kept = unsafe { exec.AllocVec(32, t::MEMF_ANY).ok_or("AllocVec failed")?.into_raw() };
        // SAFETY: into_raw gave up the allocation, which is freed here once.
        unsafe { amiga_sys::exec::FreeVec(exec.as_raw(), kept.as_ptr().cast()) };

        let task = exec.FindTask(None).ok_or("FindTask(NULL) returned NULL")?;
        // SAFETY: the calling task's own structure.
        ensure!(unsafe { (*task.as_ptr()).tc_Node.ln_Type } == t::NT_PROCESS as u8);
        ensure!(exec.FindTask(c"no such task, surely").is_none());
        ensure!(exec.Wait(0) == 0);
        let before = exec.SetSignal(0, 0);
        ensure!(exec.SetSignal(t::SIGBREAKF_CTRL_F, t::SIGBREAKF_CTRL_F) == before);
        ensure!(exec.Wait(t::SIGBREAKF_CTRL_F) == t::SIGBREAKF_CTRL_F);
        ensure!(exec.SetSignal(0, 0) & t::SIGBREAKF_CTRL_F == 0);
    }
    // SAFETY: the library is closed once.
    unsafe {
        let library = exec.OpenLibrary(c"utility.library", 37).ok_or("OpenLibrary failed")?;
        exec.CloseLibrary(library);
        ensure!(exec.OpenLibrary(c"no-such.library", 0).is_none());
    }

    // Tag lists, read back by utility.library.
    println!("ndk: tags");
    let utility = Utility::open(37).map_err(failed)?;
    let title = c"typed tags";
    let mut number = 7u32;
    let tags = Tags::new()
        .tag(t::WA_Title, title)
        .tag(t::WA_Width, 320u32)
        .tag(t::WA_CloseGadget, true)
        .tag(t::WA_Left, -4i32)
        .tag(t::WA_Gadgets, &mut number);
    ensure!(tags.as_slice().len() == 6 && tags.as_slice()[5].ti_Tag == t::TAG_DONE);
    ensure!(Tags::new().as_slice().len() == 1);
    // SAFETY: the list is terminated and outlives the calls.
    unsafe {
        ensure!(utility.GetTagData(t::WA_Width, 0, &tags) == 320);
        ensure!(utility.GetTagData(t::WA_CloseGadget, 0, &tags) == 1);
        ensure!(utility.GetTagData(t::WA_Left, 0, &tags) == -4i32 as u32);
        ensure!(utility.GetTagData(t::WA_Title, 0, &tags) == title.as_ptr() as u32);
        ensure!(utility.GetTagData(t::WA_Height, 99, &tags) == 99);
        ensure!(utility.GetTagData(t::WA_Height, 98, None) == 98);
        let found = utility.FindTagItem(t::WA_Width, &tags).ok_or("FindTagItem failed")?;
        ensure!(found.as_ptr().cast_const() == &raw const tags.as_slice()[1]);
        ensure!(utility.FindTagItem(t::WA_Height, &tags).is_none());
        // A list continued in another, and a full one.
        let rest = Tags::new().tag(t::WA_Height, 77u32);
        let chained = Tags::new().tag(t::WA_Top, 5u32).more(&rest);
        ensure!(chained.as_slice().len() == 2 && chained.as_slice()[1].ti_Tag == t::TAG_MORE);
        ensure!(utility.GetTagData(t::WA_Height, 0, &chained) == 77);
        ensure!(utility.GetTagData(t::WA_Top, 0, &chained) == 5);
        let mut full = Tags::new();
        for index in 0..Tags::CAPACITY as u32 {
            full = full.tag(t::TAG_USER + index, index + 100);
        }
        let full = full.more(&rest);
        ensure!(full.as_slice().len() == Tags::CAPACITY + 1);
        ensure!(utility.GetTagData(t::TAG_USER + 15, 0, &full) == 115);
        ensure!(utility.GetTagData(t::WA_Height, 0, &full) == 77);
        ensure!(utility.TagInArray(t::WA_Width, [t::WA_Left, t::WA_Width, t::TAG_DONE].as_mut_ptr()));
        ensure!(!utility.TagInArray(t::WA_Height, [t::WA_Left, t::TAG_DONE].as_mut_ptr()));
    }

    // DOS through its reviewed methods: no unsafe, files and locks close themselves.
    println!("ndk: dos");
    {
        use amiga_sys::dos::{Access, Error, OpenMode, SeekFrom};
        let name = c"RAM:novus-ndk-check";
        let dos_error = |error: Error| error.to_string();
        let output = dos.Output().ok_or("no output handle")?;
        ensure!(!output.as_raw().is_null() && dos.Input().is_some());
        let missing = dos.Open(c"RAM:no/such/file", OpenMode::Old).err().ok_or("missing file opened")?;
        ensure!(missing.code == t::ERROR_OBJECT_NOT_FOUND as i32 || missing.code == t::ERROR_DIR_NOT_FOUND as i32);
        ensure!(dos.IoErr() == missing.code);
        ensure!(missing.to_string() == format!("AmigaDOS error {}", missing.code));

        let file = dos.Open(name, OpenMode::New).map_err(dos_error)?;
        ensure!(dos.Write(&file, b"typed handles") == Ok(13));
        ensure!(dos.Write(&file, b"") == Ok(0));
        ensure!(dos.Seek(&file, 6, SeekFrom::Beginning) == Ok(13));
        let mut read = [0u8; 16];
        ensure!(dos.Read(&file, &mut read) == Ok(7) && &read[..7] == b"handles");
        ensure!(dos.Read(&file, &mut read) == Ok(0));
        ensure!(dos.Seek(&file, -7, SeekFrom::End) == Ok(13));
        ensure!(dos.Read(&file, &mut read[..3]) == Ok(3) && &read[..3] == b"han");
        ensure!(!dos.IsInteractive(&file));
        let file = dos.SetMode(file).err().ok_or("a file went raw")?;
        ensure!(dos.Close(file) == Ok(()));

        // A dropped file is closed: an exclusive lock then succeeds.
        let reopened = dos.Open(name, OpenMode::Old).map_err(dos_error)?;
        ensure!(dos.Lock(name, Access::Write).is_err());
        drop(reopened);
        let exclusive = dos.Lock(name, Access::Write).map_err(dos_error)?;
        // SAFETY: the lock is held; its FileLock is read, not written.
        ensure!(unsafe { (*exclusive.as_raw().to_ptr::<t::FileLock>()).fl_Access } == t::ACCESS_WRITE);
        ensure!(dos.DeleteFile(name).is_err());
        dos.UnLock(exclusive);
        let shared = dos.Lock(name, Access::Read).map_err(dos_error)?;
        ensure!(dos.Lock(name, Access::Read).is_ok());
        drop(shared);
        ensure!(dos.DeleteFile(name) == Ok(()));
        ensure!(dos.Lock(name, Access::Read).is_err());

        // A handle taken out of its guard is the caller's to close.
        // SAFETY: the handle is closed below.
        let raw = unsafe { dos.Open(name, OpenMode::New).map_err(dos_error)?.into_raw() };
        // SAFETY: into_raw gave up the open handle, which is closed here once.
        ensure!(unsafe { amiga_sys::dos::Close(dos.as_raw(), raw) } != 0);
        ensure!(dos.DeleteFile(name) == Ok(()));

        // A console: interactive, switchable to raw mode, and it answers a
        // Window Bounds Report request without any key being pressed.
        let console = dos.Open(c"CON:0/0/400/100/novus-ndk-check", OpenMode::New).map_err(dos_error)?;
        ensure!(dos.IsInteractive(&console));
        ensure!(!dos.WaitForChar(&console, 1000));
        // A console answers a seek with zero and an error code: not a position.
        ensure!(dos.Seek(&console, 0, SeekFrom::Current).is_err());
        let console = dos.SetMode(console).map_err(|_| "a console did not go raw")?;
        ensure!(dos.Write(&console, b"\x9b0 q") == Ok(4));
        let mut report = Vec::new();
        while report.len() < 32 && dos.WaitForChar(&console, 2_000_000) {
            let mut byte = [0u8];
            ensure!(dos.Read(&console, &mut byte) == Ok(1));
            report.push(byte[0]);
            if byte[0] == b'r' {
                break;
            }
        }
        ensure!(report.starts_with(b"\x9b1;1;") && report.ends_with(b" r"));
        ensure!(dos.Close(console.into_file()) == Ok(()));

        // From a plain Exec task DOS is not called at all. No such task can run
        // this code, so this process is marked as one for the length of the calls.
        let task = exec.FindTask(None).ok_or("no task")?;
        // SAFETY: the calling task's own node type, restored before any DOS call.
        let refused = unsafe {
            (*task.as_ptr()).tc_Node.ln_Type = t::NT_TASK as u8;
            let refused = (dos.Open(name, OpenMode::New).err(), dos.Lock(name, Access::Read).err(),
                           dos.DeleteFile(name).err(), dos.Input().is_none(), dos.Output().is_none(), dos.IoErr());
            dos.Delay(1);
            (*task.as_ptr()).tc_Node.ln_Type = t::NT_PROCESS as u8;
            refused
        };
        ensure!(refused == (Some(Error::NOT_A_PROCESS), Some(Error::NOT_A_PROCESS), Some(Error::NOT_A_PROCESS), true, true, 0));
        ensure!(Error::NOT_A_PROCESS.to_string() == "AmigaDOS called from a task that is not a process");
        // The refused Open made no file.
        ensure!(dos.Lock(name, Access::Read).is_err());

        // The process's own handles are not closed by their guards.
        ensure!(dos.Close(output) == Ok(()));
        let output = dos.Output().ok_or("output handle closed")?;
        ensure!(dos.Write(&output, b"ndk: output still open\n") == Ok(23));
        dos.Delay(0);
        dos.Delay(1);
        if let Some(input) = dos.Input() {
            // Whatever the input is, a zero wait must return.
            let _ = dos.WaitForChar(&input, 0);
        }
    }

    // Intuition and graphics: a window on the default public screen.
    println!("ndk: window");
    {
        use amiga_sys::intuition::WindowTag;
        let screen = intuition.LockPubScreen(None).ok_or("LockPubScreen failed")?;
        ensure!(intuition.LockPubScreen(c"no such screen").is_none());
        let mut window = intuition.OpenWindowTagList(&[
            WindowTag::Screen(&screen), WindowTag::Title(title), WindowTag::Width(200), WindowTag::Height(60),
            WindowTag::IDCMP(t::IDCMP_CLOSEWINDOW),
        ]).ok_or("OpenWindowTagList failed")?;
        // SAFETY: the window is open; its title is read.
        let shown = unsafe { std::ffi::CStr::from_ptr((*window.as_raw().as_ptr()).Title.cast()) };
        let sound = window.width() == 200 && window.height() == 60 && window.screen() == screen.as_raw()
            && shown == title
            && intuition.ModifyIDCMP(&mut window, t::IDCMP_CLOSEWINDOW | t::IDCMP_VANILLAKEY)
            && intuition.WindowLimits(&window, 50, 30, 400, 200)
            && !intuition.WindowLimits(&window, 300, 0, 0, 0);
        // SAFETY: the window's RastPort is valid until the window closes, after the borrow ends.
        let port = unsafe { amiga_sys::graphics::RastPort::from_raw(&graphics, window.rast_port()) };
        graphics.Move(&port, 10, 20);
        let moved = port.position() == (10, 20);
        graphics.SetAPen(&port, 1);
        graphics.Text(&port, b"ndk");
        drop(port);
        intuition.CloseWindow(window);
        intuition.UnlockPubScreen(screen);
        ensure!(sound && moved);
    }
    ndk::run(&[])?;
    println!("ndk versions: dos {} exec {} graphics {} intuition {}",
        dos.version(), exec.version(), graphics.version(), intuition.version());
    Ok(())
}

fn memory() -> Check {
    {
        use std::os::amigaos::memory::{Chip, Public};
        // The parameter type rejects a `Vec` that is not in chip RAM at compile time.
        fn last(words: &Vec<u16, Chip>) -> Option<u16> {
            words.last().copied()
        }
        let mut chip = Vec::new_in(Chip);
        chip.extend_from_slice(&[0x1234u16; 64]);
        chip.resize(4096, 0x5678);
        // Chip RAM is the first 2 MiB of the address space.
        ensure!((chip.as_ptr() as usize) < 0x20_0000);
        ensure!(chip[63] == 0x1234 && last(&chip) == Some(0x5678));
        ensure!(size_of::<Vec<u16, Chip>>() == size_of::<Vec<u16>>());
        let boxed = Box::new_in(7u32, Public);
        ensure!(*boxed == 7);
        let empty: Vec<u8, _> = Vec::new_in(Chip);
        ensure!(empty.capacity() == 0);
    }
    unsafe extern "C" {
        fn memcpy(destination: *mut std::ffi::c_void, source: *const std::ffi::c_void, length: usize) -> *mut std::ffi::c_void;
        fn memmove(destination: *mut std::ffi::c_void, source: *const std::ffi::c_void, length: usize) -> *mut std::ffi::c_void;
        fn memset(destination: *mut std::ffi::c_void, value: i32, length: usize) -> *mut std::ffi::c_void;
    }

    let pattern: [u8; 128] = std::array::from_fn(|index| (index as u8).wrapping_mul(37).wrapping_add(11));
    for length in [0, 1, 2, 3, 4, 7, 15, 16, 17, 31, 32, 33, 63, 64, 65, 79, 80] {
        for source in 0..16 {
            for destination in 0..16 {
                let mut copied = [0xa5; 128];
                // SAFETY: both ranges fit their distinct 128-byte arrays.
                let result = unsafe {
                    memcpy(copied.as_mut_ptr().add(destination).cast(), pattern.as_ptr().add(source).cast(), length)
                };
                if result != copied.as_mut_ptr().wrapping_add(destination).cast() ||
                    copied.iter().enumerate().any(|(index, byte)| *byte != if (destination..destination + length).contains(&index) {
                        pattern[source + index - destination]
                    } else {
                        0xa5
                    }) {
                    return Err(format!("memcpy length={length} source={source} destination={destination}"));
                }

                let mut moved = pattern;
                // SAFETY: both ranges fit the same array; memmove permits overlap.
                let result = unsafe {
                    memmove(moved.as_mut_ptr().add(destination).cast(), moved.as_ptr().add(source).cast(), length)
                };
                if result != moved.as_mut_ptr().wrapping_add(destination).cast() ||
                    moved.iter().enumerate().any(|(index, byte)| *byte != if (destination..destination + length).contains(&index) {
                        pattern[source + index - destination]
                    } else {
                        pattern[index]
                    }) {
                    return Err(format!("memmove length={length} source={source} destination={destination}"));
                }
            }
        }
        for destination in 0..16 {
            for value in [0, 1, 0x7f, 0x80, 0xff, 0x1234] {
                let mut filled = pattern;
                // SAFETY: the destination range fits the 128-byte array.
                let result = unsafe { memset(filled.as_mut_ptr().add(destination).cast(), value, length) };
                if result != filled.as_mut_ptr().wrapping_add(destination).cast() ||
                    filled.iter().enumerate().any(|(index, byte)| *byte != if (destination..destination + length).contains(&index) {
                        value as u8
                    } else {
                        pattern[index]
                    }) {
                    return Err(format!("memset length={length} destination={destination} value={value}"));
                }
            }
        }
    }

    #[repr(align(64))]
    struct Aligned([u8; 64]);

    let system = amiga::Exec::attach().map_err(text)?;
    ensure!(system.cpu_class() >= CpuClass::M68020);
    let graphics = amiga::Graphics::open(&system).map_err(text)?;
    let rtg = graphics.rtg_modes_available();
    let revisions = unsafe { (*graphics.raw()).ChipRevBits0 };
    println!("hardware: {:?}, {:?}, {:?} ({revisions:#x}), registered RTG modes: {rtg}", system.cpu_class(), system.fpu_class(), graphics.chipset());
    {
        use std::os::amigaos::version;
        let os = version::os();
        let dos = version::library(c"dos.library").ok_or("dos.library version")?;
        let graphics = version::library(c"graphics.library").ok_or("graphics.library version")?;
        println!("versions: exec {}.{}, dos {}.{}, graphics {}.{}", os.major, os.revision, dos.major, dos.revision, graphics.major, graphics.revision);
        ensure!(os.major >= version::OS_2_04 && dos.major >= version::OS_2_04);
        ensure!(version::library(c"novus-no-such.library").is_none());
    }
    ensure!(Memory::CHIP.available_bytes() > 0);
    ensure!(Memory::CHIP.largest_available_block() > 0);

    let base = amiga::sys::exec_base();
    let mut chip: Vec<u16, Memory> = Vec::with_capacity_in(1024, Memory::CHIP);
    chip.extend(0..2048);
    ensure!(chip[2047] == 2047);
    // SAFETY: the pointer refers to a live allocation.
    let kind = unsafe { exec::TypeOfMem(base, chip.as_ptr().cast()) };
    ensure!(kind & t::MEMF_CHIP != 0);

    let cleared = Box::<[u8; 256], _>::new_zeroed_in(Memory::CHIP.cleared());
    // SAFETY: the allocator returned zeroed memory.
    let cleared = unsafe { cleared.assume_init() };
    ensure!(cleared.iter().all(|&byte| byte == 0));

    let aligned = Box::new_in(Aligned([7; 64]), Memory::ANY);
    ensure!((&raw const *aligned).addr() % 64 == 0 && aligned.0[63] == 7);

    let unavailable = Memory::ANY.available_bytes().saturating_add(64 * 1024 * 1024);
    let mut fallible = Vec::<u8>::new();
    ensure!(fallible.try_reserve_exact(unavailable).is_err());
    fallible.try_reserve_exact(16).map_err(text)?;
    fallible.push(7);
    ensure!(fallible == [7]);
    let original = fallible.as_ptr();
    ensure!(fallible.try_reserve_exact(unavailable).is_err());
    ensure!(fallible == [7] && fallible.as_ptr() == original);
    fallible.try_reserve_exact(32).map_err(text)?;
    fallible.push(9);
    ensure!(fallible == [7, 9]);
    process_start_without_copy()
}

/// dos.library 47's `CreateNewProc` that cannot copy the caller's local
/// variables returns NULL and keeps the process and its stack (OS_DEFECTS.md).
/// A `std` thread, an `amiga-core` worker and a `std` command ask for no copy,
/// so with a local variable too large to copy, starting one must lose nothing.
fn process_start_without_copy() -> Check {
    struct Idle;
    impl amiga::Work for Idle {
        fn run(&mut self, _: u32) {}
    }
    const VARIABLE: &std::ffi::CStr = c"NovusCopyVarsProbe";
    const THREAD: &std::ffi::CStr = c"NovusCopyVarsThread";
    const WORKER: &std::ffi::CStr = c"NovusCopyVarsWorker";
    const STACK: u32 = 64 * 1024;
    let base = amiga::sys::exec_base();
    let dos = Dos::open(0).ok_or("cannot open dos.library")?;
    let free = |requirements| unsafe { exec::AvailMem(base, requirements) };
    // Has the low-memory handlers expunge what they can now, so that they do
    // not free memory while it is measured.
    let expunge = || unsafe {
        let memory = exec::AllocMem(base, 0x7fff_fff0, t::MEMF_PUBLIC);
        if !memory.is_null() {
            exec::FreeMem(base, memory, 0x7fff_fff0);
        }
    };
    let gone = |name: &std::ffi::CStr| (0..250).any(|_| unsafe {
        exec::Forbid(base);
        let task = exec::FindTask(base, name.as_ptr().cast());
        exec::Permit(base);
        task.is_null() || { dos::Delay(dos.raw(), 1); false }
    });
    let thread = || thread::Builder::new().name("NovusCopyVarsThread".into())
        .stack_size(STACK as usize).spawn(|| ()).is_ok_and(|handle| handle.join().is_ok());
    let worker = || amiga::Worker::start(&dos, WORKER, Idle).is_ok();
    // The Shell's internal `Set`, which runs no code of its own.
    let command = || process::Command::new("Set").stdout(process::Stdio::null())
        .stderr(process::Stdio::null()).status().is_ok_and(|status| status.success());
    // The bytes a start lost, and whether it started. A command's process has
    // no name of its own: its end is awaited by the memory coming back.
    let lost = |start: &dyn Fn() -> bool, name: Option<&std::ffi::CStr>| -> Result<(i64, bool), String> {
        unsafe { dos::Delay(dos.raw(), 5) };
        expunge();
        let before = free(t::MEMF_ANY);
        let started = start();
        ensure!(name.is_none_or(|name| gone(name)));
        let mut lost = 0;
        for _ in 0..25 {
            unsafe { dos::Delay(dos.raw(), 5) };
            lost = i64::from(before) - i64::from(free(t::MEMF_ANY));
            if lost == 0 || name.is_some() {
                break;
            }
        }
        Ok((lost, started))
    };
    // What a first start keeps for good is not counted.
    ensure!(thread() && worker() && command());
    // A variable of SIZE, then every free block of SIZE or more cut down to
    // half of it: no block can hold a copy, and the halves hold a process.
    const SIZE: u32 = 512 * 1024;
    let mut taken: Vec<(*mut std::ffi::c_void, u32)> = Vec::with_capacity(64);
    // Never grows the list, which would allocate while memory is short.
    let take = |taken: &mut Vec<_>, size| {
        let memory = if taken.len() < taken.capacity() { unsafe { exec::AllocMem(base, size, t::MEMF_ANY) } } else { std::ptr::null_mut() };
        !memory.is_null() && { taken.push((memory, size)); true }
    };
    expunge();
    let result = (|| -> Check {
        ensure!(take(&mut taken, SIZE));
        let set = unsafe { dos::SetVar(dos.raw(), VARIABLE.as_ptr().cast(), taken[0].0.cast(), SIZE as i32,
            (t::GVF_LOCAL_ONLY | t::GVF_BINARY_VAR) as i32) };
        ensure!(set != 0);
        loop {
            let largest = free(t::MEMF_ANY | t::MEMF_LARGEST);
            if largest < SIZE {
                break;
            }
            ensure!(take(&mut taken, largest - SIZE / 2));
        }
        let largest = free(t::MEMF_ANY | t::MEMF_LARGEST);
        ensure!(largest >= STACK + 65_536);
        let (thread_lost, thread_started) = lost(&thread, Some(THREAD))?;
        let (worker_lost, worker_started) = lost(&worker, Some(WORKER))?;
        let (command_lost, command_started) = lost(&command, None)?;
        println!("process start without copy: variable {SIZE}, largest block {largest}: \
            thread started {thread_started}, lost {thread_lost}; worker started {worker_started}, lost {worker_lost}; \
            command on main started {command_started}, lost {command_lost}");
        ensure!(thread_lost == 0 && worker_lost == 0 && command_lost == 0);
        Ok(())
    })();
    unsafe {
        dos::DeleteVar(dos.raw(), VARIABLE.as_ptr().cast(), t::GVF_LOCAL_ONLY);
        for &(memory, size) in &taken {
            exec::FreeMem(base, memory, size);
        }
    }
    result
}

/// m68k returns pointers in A0 and integers in D0, so LLVM must not merge two
/// functions that differ only in returning one or the other.
#[inline(never)]
fn store_address(function: &dyn Fn(*const u32) -> usize, input: *const u32, output: &mut usize) {
    *output = function(input);
}

#[inline(never)]
fn store_pointer(function: &dyn Fn(*const u32) -> *mut u32, input: *const u32, output: &mut *mut u32) {
    *output = function(input);
}

fn merged_return_registers() -> Check {
    static TARGET: u32 = 0;
    // Constant results leave the other return register holding something else.
    let to_address: &dyn Fn(*const u32) -> usize = &|_| 0x1234_5678;
    let to_pointer: &dyn Fn(*const u32) -> *mut u32 = &|_| (&raw const TARGET).cast_mut();
    let (mut address, mut pointer) = (0, std::ptr::null_mut());
    store_address(std::hint::black_box(to_address), std::ptr::null(), &mut address);
    store_pointer(std::hint::black_box(to_pointer), std::ptr::null(), &mut pointer);
    ensure!(address == 0x1234_5678);
    ensure!(pointer == (&raw const TARGET).cast_mut());
    Ok(())
}

/// Static data aligned beyond the eight bytes of a Hunk allocation. The
/// startup code moves it to its alignment, then corrects the addresses of it
/// held in the program image and in the data itself.
#[repr(C, align(64))]
struct OverAligned {
    words: [u32; 4],
    own: &'static u32,
    image: &'static u32,
}

static IMAGE_WORD: u32 = 0x0bad_cafe;
static OVER_ALIGNED: OverAligned = OverAligned {
    words: [0x1234_5678, 0x9abc_def0, 0x0f1e_2d3c, 0x4b5a_6978],
    own: &OVER_ALIGNED.words[2],
    image: &IMAGE_WORD,
};
static TO_OVER_ALIGNED: &u32 = &OVER_ALIGNED.words[3];

fn over_aligned_statics() -> Check {
    let data = std::hint::black_box(&OVER_ALIGNED);
    ensure!((&raw const *data).addr() % 64 == 0);
    ensure!(data.words == [0x1234_5678, 0x9abc_def0, 0x0f1e_2d3c, 0x4b5a_6978]);
    ensure!(std::ptr::eq(data.own, &data.words[2]));
    ensure!(*data.image == 0x0bad_cafe);
    ensure!(std::ptr::eq(*std::hint::black_box(&TO_OVER_ALIGNED), &data.words[3]));
    Ok(())
}

fn core_helpers() -> Check {
    merged_return_registers()?;
    over_aligned_statics()?;
    owners::check()?;
    struct CountWake(AtomicI32);
    impl Wake for CountWake {
        fn wake(self: Arc<Self>) { self.0.fetch_add(1, Ordering::SeqCst); }
        fn wake_by_ref(self: &Arc<Self>) { self.0.fetch_add(1, Ordering::SeqCst); }
    }
    struct CountDrop(Arc<AtomicI32>);
    impl Drop for CountDrop {
        fn drop(&mut self) { self.0.fetch_add(1, Ordering::SeqCst); }
    }
    ensure!((RETURN_OK, RETURN_WARN, RETURN_ERROR, RETURN_FAIL) == (0, 5, 10, 20));
    ensure!(std::hint::black_box(0x1234_5678_u32).swap_bytes() == 0x7856_3412);
    ensure!(std::hint::black_box(0x1234_5678_u32).rotate_left(16) == 0x5678_1234);
    ensure!(std::hint::black_box(0x1234_5678_u32).rotate_right(16) == 0x5678_1234);
    for (number, divisor, quotient, remainder) in [
        (0_u64, 1_u64, 0_u64, 0_u64),
        (0xffff_ffff, 3, 0x5555_5555, 0),
        (0x1_0000_0000, 0xffff_ffff, 1, 1),
        (0xffff_fffe_ffff_ffff, 0xffff_ffff, 0xffff_ffff, 0xffff_fffe),
        (u64::MAX, 0x8000_0000, 0x1_ffff_ffff, 0x7fff_ffff),
        (0x1234_5678_9abc_def0, 0x1357_9bdf, 0xf0f0_f0ff, 0x0347_8bcf),
        (u64::MAX, 0x1_0000_0001, 0xffff_ffff, 0),
        (u64::MAX, 1, u64::MAX, 0),
    ] {
        let number = std::hint::black_box(number);
        let divisor = std::hint::black_box(divisor);
        ensure!(number / divisor == quotient);
        ensure!(number % divisor == remainder);
    }
    for (number, divisor, quotient, remainder) in [
        (i64::MIN, 3_i64, -3_074_457_345_618_258_602_i64, -2_i64),
        (-0x123_4567_89ab_cdef, 0x1357_9bdf, -252_645_135, -307_665_630),
        (i64::MAX, -0x7fff_ffff, -4_294_967_298, 1),
    ] {
        let number = std::hint::black_box(number);
        let divisor = std::hint::black_box(divisor);
        ensure!(number / divisor == quotient);
        ensure!(number % divisor == remainder);
    }
    for (input, expected) in [
        (0_u32, 0),
        (0x0000_0400, 1),
        (0x003f_fc00, 4095),
        (0x1234_5678, 3349),
        (u32::MAX, 4095),
    ] {
        let actual = (std::hint::black_box(input) >> 10) & 4095;
        if actual != expected {
            return Err(format!("bitfield({input:#010x}) = {actual}, expected {expected}"));
        }
    }
    for (input, expected) in [
        (1, 31),
        (0x8000_0000, 0),
        (0x00f0_0000, 8),
        (u32::MAX, 0),
        (0_u32, 32),
    ] {
        let actual = std::hint::black_box(input).leading_zeros();
        if actual != expected {
            return Err(format!("leading_zeros({input:#010x}) = {actual}, expected {expected}"));
        }
    }
    for (input, expected) in [
        (0_u32, 32),
        (1, 0),
        (0x8000_0000, 31),
        (0x1234_0000, 18),
        (u32::MAX, 0),
    ] {
        let actual = std::hint::black_box(input).trailing_zeros();
        if actual != expected {
            return Err(format!("trailing_zeros({input:#010x}) = {actual}, expected {expected}"));
        }
    }
    for (input, leading, trailing) in [
        (0_u8, 8, 8),
        (1, 7, 0),
        (0x80, 0, 7),
        (0x10, 3, 4),
        (u8::MAX, 0, 0),
    ] {
        let value = std::hint::black_box(input);
        ensure!(value.leading_zeros() == leading);
        ensure!(value.trailing_zeros() == trailing);
    }
    for (input, leading, trailing) in [
        (0_u16, 16, 16),
        (1, 15, 0),
        (0x8000, 0, 15),
        (0x1234, 3, 2),
        (u16::MAX, 0, 0),
    ] {
        let value = std::hint::black_box(input);
        ensure!(value.leading_zeros() == leading);
        ensure!(value.trailing_zeros() == trailing);
    }
    for (input, expected) in [
        (&b""[..], None),
        (b"0", Some(0)),
        (b"4294967295", Some(u32::MAX)),
        (b"4294967296", None),
        (b"-1", None),
        (b"1 ", None),
        (b"12x", None),
    ] {
        ensure!(parse_decimal_u32(input) == expected);
    }
    let dos = Dos::open(0).ok_or("cannot open dos.library")?;
    ensure!(dos.format_volume(c"DH0:", c"bad/label", 0x444F5303) == Err(FormatError::InvalidName));
    // A mount that finds no handler for its filesystem gives back what it made.
    let spec = amiga_core::mount::MountSpec {
        name: c"NOVUSX", driver: c"novus-none.device", unit: 0,
        env: [16, 128, 0, 2, 1, 11, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0x7fff_ffff, 0x4e4f_5600],
        image: None,
    };
    let available = || unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), amiga_sys::types::MEMF_ANY) };
    let free = available();
    let mounted = amiga_core::mount::mount_default_filesystem(&dos, &spec);
    let after = available();
    if mounted != Err(amiga_core::mount::MountError::HandlerUnavailable) || after + 64 < free {
        return Err(format!("line {}: {mounted:?}, free {free} before, {after} after", line!()));
    }
    ensure!(writeln!(&mut dos.stdout(), "CORE {}", u32::MAX).is_ok());
    let cstring = std::ffi::CString::new(format!("len{}", env::args().count())).map_err(text)?;
    let cstring_view = unsafe { std::ffi::CStr::from_ptr(cstring.as_ptr()) };
    ensure!(cstring_view.to_bytes().len() == cstring.as_bytes().len());
    let mut polls = 0;
    let mut pending_once = std::pin::pin!(std::future::poll_fn(|cx| {
        polls += 1;
        cx.waker().wake_by_ref();
        if polls == 1 { Poll::Pending } else { Poll::Ready(polls) }
    }));
    let wake_count = Arc::new(CountWake(AtomicI32::new(0)));
    let waker = Waker::from(Arc::clone(&wake_count));
    let mut context = Context::from_waker(&waker);
    ensure!(pending_once.as_mut().poll(&mut context) == Poll::Pending);
    ensure!(wake_count.0.load(Ordering::SeqCst) == 1);
    ensure!(pending_once.as_mut().poll(&mut context) == Poll::Ready(2));
    waker.clone().wake();
    ensure!(wake_count.0.load(Ordering::SeqCst) == 3);
    let mut awaited = std::pin::pin!(async { std::future::ready(42).await });
    ensure!(awaited.as_mut().poll(&mut context) == Poll::Ready(42));
    let drop_count = Arc::new(AtomicI32::new(0));
    let guard = CountDrop(Arc::clone(&drop_count));
    let mut cancelled = Box::pin(async move {
        let _guard = guard;
        std::future::pending::<()>().await;
    });
    ensure!(cancelled.as_mut().poll(&mut context) == Poll::Pending);
    drop(cancelled);
    ensure!(drop_count.load(Ordering::SeqCst) == 1);
    Ok(())
}

fn entropy() -> Check {
    fn samples() -> ([u8; 640], [u8; 640]) {
        let mut first = [0u8; 640];
        let mut second = [0u8; 640];
        SystemRng.fill_bytes(&mut first);
        SystemRng.fill_bytes(&mut second);
        (first, second)
    }
    let (first, second) = std::panic::catch_unwind(samples).map_err(|_| "SystemRng panicked")?;
    ensure!(first.iter().any(|byte| *byte != 0));
    ensure!(first != second);
    let gate = Arc::new(Barrier::new(4));
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let gate = Arc::clone(&gate);
            thread::spawn(move || {
                gate.wait();
                let mut bytes = [0u8; 640];
                SystemRng.fill_bytes(&mut bytes);
                bytes
            })
        })
        .collect();
    let mut seen = vec![first, second];
    for worker in workers {
        let bytes = worker.join().map_err(|_| "SystemRng worker panicked")?;
        ensure!(bytes.iter().any(|byte| *byte != 0));
        ensure!(seen.iter().all(|prior| prior != &bytes));
        seen.push(bytes);
    }
    Ok(())
}

fn entropy_stress() -> Check {
    entropy()?;
    let gate = Arc::new(Barrier::new(4));
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let gate = Arc::clone(&gate);
            thread::spawn(move || -> Result<Vec<[u8; 32]>, &'static str> {
                gate.wait();
                let mut prefixes = Vec::with_capacity(64);
                for _ in 0..64 {
                    let mut bytes = [0u8; 256];
                    SystemRng.fill_bytes(&mut bytes);
                    if bytes.iter().all(|byte| *byte == 0) {
                        return Err("empty random block");
                    }
                    let mut prefix = [0u8; 32];
                    prefix.copy_from_slice(&bytes[..32]);
                    prefixes.push(prefix);
                }
                Ok(prefixes)
            })
        })
        .collect();
    let mut seen = HashSet::new();
    for worker in workers {
        for prefix in worker.join().map_err(|_| "SystemRng worker panicked")?? {
            ensure!(seen.insert(prefix));
        }
    }
    ensure!(seen.len() == 256);
    Ok(())
}

fn main() {
    let args: Vec<_> = env::args().collect();
    if args.get(1).is_some_and(|arg| arg == "--novus-child") {
        let valid = args.len() == 11
            && args[2] == "two words"
            && args[3] == "quote\"mark"
            && args[4] == "star*"
            && args[5] == "dollar$"
            && args[6].is_empty()
            && args[7] == "semi;colon"
            && args[8] == "two  spaces"
            && args[9] == "héllo"
            && args[10] == "star*n";
        if !valid {
            let _ = fs::write("SYS:std-child-args.txt", format!("{args:?}"));
        }
        process::exit(if valid { 5 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-cwd") {
        let valid = env::current_dir().is_ok_and(|dir| dir.to_string_lossy().ends_with("std-child-dir"));
        process::exit(if valid { 6 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-stdio") {
        let written = std::io::stdout().write_all(b"stdout").is_ok()
            && std::io::stderr().write_all(b"stderr").is_ok();
        process::exit(if written { 7 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-stdin") {
        let mut input = String::new();
        let read = std::io::stdin().read_to_string(&mut input).is_ok();
        process::exit(if read && input == "stdin" { 8 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-env") {
        let expected = args.get(2).map(String::as_str);
        let valid = env::var("NOVUS_CHILD_TEST").is_ok_and(|value| Some(value.as_str()) == expected)
            && env::current_exe().is_ok_and(|path| path.file_name().is_some_and(|name| name == "stdcheck"))
            && fs::metadata("PROGDIR:stdcheck").is_ok();
        process::exit(if valid { 14 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-env-large") {
        let valid = env::var("NOVUS_CHILD_TEST").is_ok_and(|value| value.len() == 70_000
            && value.bytes().all(|byte| byte == b'L'))
            && env::vars_os().any(|(name, value)| name == "NOVUS_CHILD_TEST"
                && value.len() == 70_000);
        process::exit(if valid { 14 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-env-threads") {
        if let Err(error) = env_threads() {
            println!("FAIL env threads: {error}");
            process::exit(20);
        }
        process::exit(15);
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-env-absent") {
        // The named other variable, if any, must still have been inherited.
        let other = args.get(2).map(String::as_str).filter(|expected| !expected.is_empty());
        let valid = env::var_os("NOVUS_CHILD_TEST").is_none()
            && env::var("NOVUS_CHILD_OTHER").ok().as_deref() == other;
        process::exit(if valid { 14 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-hold") {
        ndk::exit::hold(args.get(2).map_or("", String::as_str));
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-display") {
        ndk::display::hold(args.get(2).map_or("", String::as_str));
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-hold-core") {
        owners::hold(args.get(2).map_or("", String::as_str), args.get(3).map_or("0", String::as_str));
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-ends") {
        ndk::exit::ends();
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-lowlevel") {
        ndk::lowlevel::hold(args.get(2).map_or("", String::as_str));
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-console") {
        ndk::console::hold(args.get(2).map_or("", String::as_str), args.get(3).map_or("", String::as_str));
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-nest") {
        ndk::exit::nest(args.get(2).map_or("", String::as_str));
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-break") {
        if !std::os::amigaos::process::set_break_exit(false) {
            process::exit(22);
        }
        for _ in 0..200 {
            let signals = unsafe { exec::SetSignal(amiga::sys::exec_base(), 0, t::SIGBREAKF_CTRL_C) };
            if signals & t::SIGBREAKF_CTRL_C != 0 {
                process::exit(21);
            }
            thread::sleep(Duration::from_millis(50));
        }
        process::exit(9);
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-exit") {
        process::exit(9);
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-path") {
        let valid = env::current_exe().is_ok_and(|path| path.file_name().is_some_and(|name| name == "std-path-child"))
            && fs::metadata("PROGDIR:std-path-child").is_ok();
        process::exit(if valid { 9 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-join") {
        let _ = thread::spawn(|| thread::sleep(Duration::from_secs(10))).join();
        process::exit(9);
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-sleep") {
        thread::sleep(Duration::from_secs(10));
        process::exit(9);
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-detached") {
        thread::sleep(Duration::from_millis(1500));
        let written = fs::write(SPAWN_MARKER, b"child finished").is_ok();
        process::exit(if written { 9 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-exe") {
        let valid = args.get(2).is_some_and(|expected| {
            env::current_exe().is_ok_and(|path| path.to_string_lossy() == expected.as_str())
        }) && fs::metadata("PROGDIR:stdcheck").is_ok();
        process::exit(if valid { 11 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-stdin-eof") {
        let mut byte = [0];
        let eof = std::io::stdin().read(&mut byte).is_ok_and(|count| count == 0);
        process::exit(if eof { 12 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-output-large") {
        let wrote = std::io::stdout().write_all(&vec![b'O'; 70_000]).is_ok()
            && std::io::stderr().write_all(&vec![b'E'; 40_000]).is_ok();
        process::exit(if wrote { 13 } else { 20 });
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-child-exit-10") {
        let dos = Dos::startup().expect("dos.library unavailable");
        // A real child can exit 10 with the same IoErr as a missing command.
        unsafe { dos::SetIoErr(dos.raw(), 205) };
        process::exit(10);
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-spawn-check") {
        let line = match child_spawn() {
            Ok(()) => "PASS spawn\n".to_owned(),
            Err(error) => format!("FAIL spawn: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-path-search-check") {
        let line = match child_path_search() {
            Ok(()) => "PASS path search\n".to_owned(),
            Err(error) => format!("FAIL path search: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-resident-check") {
        let line = match child_resident() {
            Ok(()) => "PASS resident command\n".to_owned(),
            Err(error) => format!("FAIL resident command: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-output-check") {
        let line = match child_output() {
            Ok(()) => "PASS command output\n".to_owned(),
            Err(error) => format!("FAIL command output: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-pipe-probe") {
        let line = match pipe_handler_probe().and_then(|reader_opened_first| {
            ensure!(reader_opened_first);
            pipe_std_check()
        }) {
            Ok(()) => "PASS pipe handler and std pipe\n".to_owned(),
            Err(error) => format!("FAIL pipe handler probe: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-spawn-detach-check") {
        spawn_detached().expect("cannot launch detached child");
        println!("spawn: parent returning");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-spawn-marker-check") {
        let line = if fs::read(SPAWN_MARKER).is_ok_and(|value| value == b"child finished") {
            "PASS spawn detached\n"
        } else {
            "FAIL spawn detached\n"
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        let _ = fs::remove_file(SPAWN_MARKER);
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-np-exit-check") {
        let line = match np_exit_probe() {
            Ok(()) => "PASS NP_ExitCode\n".to_owned(),
            Err(error) => format!("FAIL NP_ExitCode: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-np-seg-check") {
        let line = match np_seg_probe() {
            Ok(()) => "PASS NP_Seglist\n".to_owned(),
            Err(error) => format!("FAIL NP_Seglist: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-command-check") {
        let line = match child_command() {
            Ok(()) => "PASS command\n".to_owned(),
            Err(error) => format!("FAIL command: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-command-missing-check") {
        let line = match child_command_missing() {
            Ok(()) => "PASS command missing\n".to_owned(),
            Err(error) => format!("FAIL command missing: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-instant-clock-check") {
        let line = match instant_clock_correction() {
            Ok(()) => "PASS instant clock\n".to_owned(),
            Err(error) => format!("FAIL instant clock: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-bare-sleep-check") {
        let line = match bare_task_sleep() {
            Ok(()) => "PASS bare task sleep, timeout, and notify\n".to_owned(),
            Err(error) => format!("FAIL bare task sleep, timeout, and notify: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-network-check") {
        let line = match network() {
            Ok(stack) => format!("PASS network {stack}\n"),
            Err(error) => format!("FAIL network: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-rng-check") {
        let line = match entropy() {
            Ok(()) => "PASS rng\n".to_owned(),
            Err(error) => format!("FAIL rng: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-rng-stress") {
        let line = match entropy_stress() {
            Ok(()) => "PASS rng stress\n".to_owned(),
            Err(error) => format!("FAIL rng stress: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-env-shadow-check") {
        let line = match env_global_shadow() {
            Ok(()) => "PASS env shadow\n".to_owned(),
            Err(error) => format!("FAIL env shadow: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-network-peer") {
        let line = match args.get(2).map(|peer| network_peer(peer)).unwrap_or_else(|| Err("missing peer".into())) {
            Ok(()) => "PASS network peer\n".to_owned(),
            Err(error) => format!("FAIL network peer: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-stack-overflow") {
        // Recursion that outgrows any stack. The entry check must end the
        // program with a stack overflow report before a frame leaves the stack.
        #[inline(never)]
        fn recurse(depth: u32) -> u32 {
            if std::hint::black_box(depth) == 0 {
                return 0;
            }
            let mut bytes = [depth as u8; 50_000];
            std::hint::black_box(&mut bytes);
            recurse(depth + 1) + bytes[49_999] as u32
        }
        let value = if args.get(2).is_some_and(|arg| arg == "thread") {
            std::thread::spawn(|| recurse(1)).join().unwrap_or(0)
        } else {
            recurse(1)
        };
        println!("FAIL stack overflow not caught: {value}");
        return;
    }
    if args.get(1).is_some_and(|arg| arg == "--novus-check") {
        let (name, check): (&str, fn() -> Check) = match args.get(2).map(String::as_str) {
            Some("args") => ("args", arguments),
            Some("collections") => ("collections", collections_and_sync),
            Some("btree-range") => ("btree-range", btree_range_regression),
            Some("simd") => ("simd", portable_simd_check),
            Some("backtrace") => ("backtrace", backtrace_check),
            Some("fs") => ("fs", filesystem),
            Some("memory") => ("memory", memory),
            Some("ndk") => ("ndk", ndk_handles),
            Some("p96-pixel-array") => ("p96-pixel-array", ndk::display::pixel_array_bounds),
            Some("miggy-profile-exit") => ("miggy-profile-exit", ndk::profile_counter_exit),
            // `ndk-only timer icon`: those libraries' checks alone, for a quick run on hardware.
            Some("ndk-only") => ("ndk-only", || ndk::run(&std::env::args().skip(3).collect::<Vec<_>>())),
            Some("env") => ("env", environment),
            Some("process") => ("process", process_identity),
            Some("time") => ("time", time),
            Some("time-worker-first") => ("time worker first", time_worker_first),
            Some("core") => ("core", core_helpers),
            Some("fpu") => ("fpu", fpu_inline_check),
            Some("fpubench") => ("fpubench", fpu_bench),
            Some("allocbench") => ("allocbench", alloc_bench),
            Some("unwind") => ("unwind", unwind_check),
            Some("thread-stress") => ("thread-stress", thread_stress),
            _ => { println!("FAIL unknown check"); return; }
        };
        println!("checking {name}");
        let line = match check() {
            Ok(()) => format!("PASS {name}\n"),
            Err(error) => format!("FAIL {name}: {error}\n"),
        };
        print!("{line}");
        fs::write(RESULT_FILE, line).expect("cannot write result file");
        return;
    }
    let checks: [(&str, fn() -> Check); 8] = [
        ("args", arguments),
        ("collections/sync", collections_and_sync),
        ("env", environment),
        ("process", process_identity),
        ("fs", filesystem),
        ("time", time),
        ("memory", memory),
        ("core helpers", core_helpers),
    ];
    let failures: Vec<String> = checks
        .iter()
        .filter_map(|(name, check)| {
            println!("checking {name}");
            check().err().map(|error| format!("{name}: {error}"))
        })
        .collect();
    let line = if failures.is_empty() {
        format!("PASS {} runtime checks\n", checks.len())
    } else {
        format!("FAIL {}\n", failures.join("; "))
    };
    print!("{line}");
    fs::write(RESULT_FILE, line).expect("cannot write result file");
}
