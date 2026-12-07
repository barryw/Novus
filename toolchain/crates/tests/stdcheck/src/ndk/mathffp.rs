//! mathffp.library: Motorola fast floating point arithmetic, in ROM.

use amiga_sys::Mathffp;

/// Bit patterns that are numbers, edge numbers, and not numbers at all.
pub const PATTERNS: [u32; 20] = [
    0, 1, 0x41, 0x80, 0xff, 0x100, 0x0001_0041, 0x0000_ff41, 0x7fff_ffff, 0x1234_5678,
    0x8000_0000, 0x8000_0080, 0x8000_0001, 0x8000_0041, 0x8000_00c1, 0x8000_007f,
    0xffff_ff7f, 0xffff_ffff, 0xffff_ff00, 0xc000_0042,
];

pub fn check() -> crate::Check {
    let Ok(ffp) = Mathffp::open(37) else {
        println!("ndk: mathffp skipped");
        return Ok(());
    };
    const ONE: u32 = 0x8000_0041;
    const TWO: u32 = 0x8000_0042;
    const THREE: u32 = 0xc000_0042;
    const HALF: u32 = 0x8000_0040;
    const MINUS_ONE: u32 = 0x8000_00c1;
    const TWO_AND_HALF: u32 = 0xa000_0042;
    const MINUS_TWO_AND_HALF: u32 = 0xa000_00c2;

    // Conversions.
    ensure!(ffp.SPFlt(0) == 0 && ffp.SPFlt(1) == ONE && ffp.SPFlt(2) == TWO && ffp.SPFlt(3) == THREE);
    ensure!(ffp.SPFlt(-1) == MINUS_ONE);
    ensure!(ffp.SPFix(THREE) == 3 && ffp.SPFix(MINUS_ONE) == -1 && ffp.SPFix(0) == 0);
    ensure!(ffp.SPFix(TWO_AND_HALF) == 2 && ffp.SPFix(MINUS_TWO_AND_HALF) == -2);
    for integer in [0, 1, -1, 7, -7, 1000, -1000, 0x7f_ffff, -0x7f_ffff, 1 << 30] {
        ensure!(ffp.SPFix(ffp.SPFlt(integer)) == integer);
    }

    // Arithmetic. SPSub subtracts its first argument from its second, and
    // SPDiv divides its second by its first.
    ensure!(ffp.SPAdd(ONE, TWO) == THREE && ffp.SPAdd(TWO, ONE) == THREE);
    ensure!(ffp.SPAdd(ONE, MINUS_ONE) == 0);
    ensure!(ffp.SPSub(ONE, THREE) == TWO && ffp.SPSub(THREE, ONE) == ffp.SPFlt(-2));
    ensure!(ffp.SPMul(TWO, THREE) == ffp.SPFlt(6) && ffp.SPMul(HALF, TWO) == ONE);
    ensure!(ffp.SPMul(THREE, 0) == 0);
    ensure!(ffp.SPDiv(TWO, ffp.SPFlt(6)) == Some(THREE));
    ensure!(ffp.SPDiv(ffp.SPFlt(6), THREE) == Some(HALF));
    ensure!(ffp.SPDiv(MINUS_ONE, THREE) == Some(ffp.SPFlt(-3)));
    ensure!(ffp.SPDiv(TWO, 0) == Some(0));
    ensure!(ffp.SPNeg(ONE) == MINUS_ONE && ffp.SPNeg(MINUS_ONE) == ONE);
    ensure!(ffp.SPAbs(MINUS_ONE) == ONE && ffp.SPAbs(ONE) == ONE);
    ensure!(ffp.SPFloor(TWO_AND_HALF) == TWO && ffp.SPCeil(TWO_AND_HALF) == THREE);
    ensure!(ffp.SPFloor(MINUS_TWO_AND_HALF) == ffp.SPFlt(-3) && ffp.SPCeil(MINUS_TWO_AND_HALF) == ffp.SPFlt(-2));

    // Comparisons: +1 when the first argument is the greater.
    ensure!(ffp.SPCmp(TWO, ONE) == 1 && ffp.SPCmp(ONE, TWO) == -1 && ffp.SPCmp(TWO, TWO) == 0);
    ensure!(ffp.SPCmp(MINUS_ONE, ONE) == -1 && ffp.SPCmp(ONE, MINUS_ONE) == 1);
    ensure!(ffp.SPTst(ONE) == 1 && ffp.SPTst(MINUS_ONE) == -1 && ffp.SPTst(0) == 0);

    // A divisor that is zero, has a zero exponent byte or is not normalised
    // is refused, never passed on: the first traps before V46 and the second
    // never returns in V46.
    ensure!(ffp.SPDiv(0, ONE).is_none() && ffp.SPDiv(0, 0).is_none());
    ensure!(ffp.SPDiv(0x41, ONE).is_none() && ffp.SPDiv(0x7fff_ffff, ONE).is_none());
    ensure!(ffp.SPDiv(0x8000_0000, ONE).is_none() && ffp.SPDiv(0xffff_ff00, ONE).is_none());
    // The smallest and largest divisors that are accepted.
    ensure!(ffp.SPDiv(0x8000_0001, 0x8000_0001) == Some(ONE) && ffp.SPDiv(0xffff_ff7f, 0xffff_ff7f) == Some(ONE));
    ensure!(ffp.SPDiv(0x8000_0080, 0x8000_0080) == Some(ONE));

    // Every vector takes every bit pattern and returns.
    let mut sum = 0u32;
    for left in PATTERNS {
        sum = sum.wrapping_add(ffp.SPFix(left) as u32);
        sum = sum.wrapping_add(ffp.SPTst(left) as u32);
        sum = sum.wrapping_add(ffp.SPAbs(left)).wrapping_add(ffp.SPNeg(left));
        sum = sum.wrapping_add(ffp.SPFloor(left)).wrapping_add(ffp.SPCeil(left));
        for right in PATTERNS {
            sum = sum.wrapping_add(ffp.SPCmp(left, right) as u32);
            sum = sum.wrapping_add(ffp.SPAdd(left, right)).wrapping_add(ffp.SPSub(left, right));
            sum = sum.wrapping_add(ffp.SPMul(left, right));
            ensure!(ffp.SPDiv(left, right).is_some() == (left & 0x8000_0000 != 0 && left & 0xff != 0));
            sum = sum.wrapping_add(ffp.SPDiv(left, right).unwrap_or(0));
        }
    }
    for integer in [i32::MIN, i32::MAX, i32::MIN + 1, 0x100_0001] {
        sum = sum.wrapping_add(ffp.SPFlt(integer));
    }
    std::hint::black_box(sum);
    Ok(())
}
