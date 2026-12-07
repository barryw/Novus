//! mathieeedoubbas.library: IEEE double precision arithmetic, on disk.

use amiga_sys::Mathieeedoubbas;

/// Numbers and the values that are not: zeros, infinities, NaN, denormals.
pub const VALUES: [f64; 18] = [
    0.0, -0.0, 1.0, -1.0, 0.5, 2.0, 1.0e300, -1.0e300, 1.0e-300, f64::MAX, f64::MIN, f64::MIN_POSITIVE,
    f64::from_bits(1), f64::INFINITY, f64::NEG_INFINITY, f64::NAN, core::f64::consts::FRAC_PI_2, 3.0e9,
];

pub fn check() -> crate::Check {
    let Ok(math) = Mathieeedoubbas::open(37) else {
        println!("ndk: mathieeedoubbas skipped");
        return Ok(());
    };
    super::mathieeesingbas::report("mathieeedoubbas", math.as_raw().cast());
    // Values whose high and low longwords both matter.
    let third = 1.0f64 / 3.0;
    ensure!(math.IEEEDPFlt(0) == 0.0 && math.IEEEDPFlt(-5) == -5.0 && math.IEEEDPFlt(i32::MAX) == 2_147_483_647.0);
    ensure!(math.IEEEDPFlt(i32::MIN) == -2_147_483_648.0);
    ensure!(math.IEEEDPFix(-5.9) == -5 && math.IEEEDPFix(5.9) == 5 && math.IEEEDPFix(2_147_483_646.5) == 2_147_483_646);
    // Overflow gives the largest integer of that sign.
    ensure!(math.IEEEDPFix(1.0e30) == i32::MAX && math.IEEEDPFix(-1.0e30) <= i32::MIN + 1);
    ensure!(math.IEEEDPAdd(1.5, 2.25) == 3.75 && math.IEEEDPAdd(4_294_967_296.0, 1.0) == 4_294_967_297.0);
    ensure!(math.IEEEDPSub(5.0, 3.0) == 2.0 && math.IEEEDPSub(3.0, 5.0) == -2.0);
    ensure!(math.IEEEDPSub(4_294_967_297.0, 4_294_967_296.0) == 1.0);
    ensure!(math.IEEEDPMul(1.5, -4.0) == -6.0 && math.IEEEDPMul(65_537.0, 65_537.0) == 4_295_098_369.0);
    ensure!(math.IEEEDPDiv(7.0, 2.0) == 3.5 && math.IEEEDPDiv(1.0, 3.0) == third);
    ensure!(math.IEEEDPMul(third, 3.0) == 1.0);
    ensure!(math.IEEEDPAbs(-third) == third && math.IEEEDPNeg(third) == -third);
    ensure!(math.IEEEDPFloor(-2.5) == -3.0 && math.IEEEDPFloor(2.5) == 2.0);
    ensure!(math.IEEEDPCeil(-2.5) == -2.0 && math.IEEEDPCeil(2.5) == 3.0);
    // More than 32 bits of integer.
    ensure!(math.IEEEDPFloor(8_589_934_592.75) == 8_589_934_592.0 && math.IEEEDPCeil(8_589_934_592.25) == 8_589_934_593.0);
    ensure!(math.IEEEDPCmp(2.0, 1.0) == 1 && math.IEEEDPCmp(1.0, 2.0) == -1 && math.IEEEDPCmp(third, third) == 0);
    // Equal high longwords: the low ones decide.
    ensure!(math.IEEEDPCmp(4_294_967_297.0, 4_294_967_296.0) == 1 && math.IEEEDPCmp(-4_294_967_297.0, -4_294_967_296.0) == -1);
    ensure!(math.IEEEDPTst(third) == 1 && math.IEEEDPTst(-third) == -1 && math.IEEEDPTst(0.0) == 0);

    // Division by zero, overflow, infinities, NaN and denormals: every
    // vector returns.
    let mut sum = 0u64;
    for left in VALUES {
        sum = sum.wrapping_add(math.IEEEDPFix(left) as u64).wrapping_add(math.IEEEDPTst(left) as u64);
        for result in [math.IEEEDPAbs(left), math.IEEEDPNeg(left), math.IEEEDPFloor(left), math.IEEEDPCeil(left)] {
            sum = sum.wrapping_add(result.to_bits());
        }
        for right in VALUES {
            sum = sum.wrapping_add(math.IEEEDPCmp(left, right) as u64);
            for result in [math.IEEEDPAdd(left, right), math.IEEEDPSub(left, right), math.IEEEDPMul(left, right), math.IEEEDPDiv(left, right)] {
                sum = sum.wrapping_add(result.to_bits());
            }
        }
    }
    // The checksum differs between the software and the FPU code path.
    println!("  sweep checksum {sum:#x}");
    Ok(())
}
