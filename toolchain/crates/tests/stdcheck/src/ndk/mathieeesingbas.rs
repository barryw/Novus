//! mathieeesingbas.library: IEEE single precision arithmetic.

use amiga_sys::Mathieeesingbas;

/// Numbers and the values that are not: zeros, infinities, NaN, denormals.
pub const VALUES: [f32; 18] = [
    0.0, -0.0, 1.0, -1.0, 0.5, 2.0, 1.0e30, -1.0e30, 1.0e-30, f32::MAX, f32::MIN, f32::MIN_POSITIVE,
    f32::from_bits(1), f32::INFINITY, f32::NEG_INFINITY, f32::NAN, core::f32::consts::FRAC_PI_2, 3.0e9,
];

/// Prints which library and processor the sweep below runs on: the results
/// are evidence for that pair only.
pub fn report(name: &str, base: *mut amiga_sys::types::Library) {
    // SAFETY: the base is an open library's and ExecBase is valid; both are only read.
    let (version, revision, attn) = unsafe { ((*base).lib_Version, (*base).lib_Revision, (*amiga_sys::exec_base()).AttnFlags) };
    println!("  {name} {version}.{revision}, AttnFlags {attn:#06x}");
}

pub fn check() -> crate::Check {
    let Ok(math) = Mathieeesingbas::open(37) else {
        println!("ndk: mathieeesingbas skipped");
        return Ok(());
    };
    super::mathieeesingbas::report("mathieeesingbas", math.as_raw().cast());
    ensure!(math.IEEESPFlt(0) == 0.0 && math.IEEESPFlt(-5) == -5.0 && math.IEEESPFlt(16_777_216) == 16_777_216.0);
    // IEEESPFix rounds toward zero, as its Autodoc says, except in version 37
    // on a machine with a floating point unit, where it rounds to nearest.
    // SAFETY: ExecBase is valid; AttnFlags is only read.
    let fpu = unsafe { (*amiga_sys::exec_base()).AttnFlags } & amiga_sys::types::AFF_68881 as u16 != 0;
    if fpu && math.version() == 37 {
        ensure!(math.IEEESPFix(-5.9) == -6 && math.IEEESPFix(5.9) == 6 && math.IEEESPFix(-5.1) == -5);
    } else {
        ensure!(math.IEEESPFix(-5.9) == -5 && math.IEEESPFix(5.9) == 5 && math.IEEESPFix(-5.1) == -5);
    }
    ensure!(math.IEEESPFix(0.0) == 0 && math.IEEESPFix(7.0) == 7 && math.IEEESPFix(-7.0) == -7);
    // Overflow gives the largest integer of that sign.
    ensure!(math.IEEESPFix(1.0e30) == i32::MAX && math.IEEESPFix(-1.0e30) <= i32::MIN + 1);
    ensure!(math.IEEESPAdd(1.5, 2.25) == 3.75 && math.IEEESPSub(5.0, 3.0) == 2.0 && math.IEEESPSub(3.0, 5.0) == -2.0);
    ensure!(math.IEEESPMul(1.5, -4.0) == -6.0 && math.IEEESPDiv(7.0, 2.0) == 3.5 && math.IEEESPDiv(1.0, 4.0) == 0.25);
    ensure!(math.IEEESPAbs(-3.5) == 3.5 && math.IEEESPAbs(3.5) == 3.5 && math.IEEESPNeg(3.5) == -3.5);
    ensure!(math.IEEESPFloor(-2.5) == -3.0 && math.IEEESPFloor(2.5) == 2.0);
    ensure!(math.IEEESPCeil(-2.5) == -2.0 && math.IEEESPCeil(2.5) == 3.0);
    ensure!(math.IEEESPCmp(2.0, 1.0) == 1 && math.IEEESPCmp(1.0, 2.0) == -1 && math.IEEESPCmp(2.0, 2.0) == 0);
    ensure!(math.IEEESPCmp(-2.0, -1.0) == -1 && math.IEEESPCmp(-1.0, -2.0) == 1);
    ensure!(math.IEEESPTst(2.0) == 1 && math.IEEESPTst(-2.0) == -1 && math.IEEESPTst(0.0) == 0);

    // Division by zero, overflow, infinities, NaN and denormals: every
    // vector returns.
    let mut sum = 0u32;
    for left in VALUES {
        sum = sum.wrapping_add(math.IEEESPFix(left) as u32).wrapping_add(math.IEEESPTst(left) as u32);
        for result in [math.IEEESPAbs(left), math.IEEESPNeg(left), math.IEEESPFloor(left), math.IEEESPCeil(left)] {
            sum = sum.wrapping_add(result.to_bits());
        }
        for right in VALUES {
            sum = sum.wrapping_add(math.IEEESPCmp(left, right) as u32);
            for result in [math.IEEESPAdd(left, right), math.IEEESPSub(left, right), math.IEEESPMul(left, right), math.IEEESPDiv(left, right)] {
                sum = sum.wrapping_add(result.to_bits());
            }
        }
    }
    for integer in [i32::MIN, i32::MAX, 0x100_0001] {
        sum = sum.wrapping_add(math.IEEESPFlt(integer).to_bits());
    }
    // The checksum differs between the software and the FPU code path.
    println!("  sweep checksum {sum:#x}");
    Ok(())
}
