//! mathtrans.library: fast floating point transcendental functions, on disk.

use amiga_sys::Mathtrans;

pub fn check() -> crate::Check {
    let Ok(trans) = Mathtrans::open(37) else {
        println!("ndk: mathtrans skipped");
        return Ok(());
    };
    const ONE: u32 = 0x8000_0041;
    let ffp = |value: f32| trans.SPFieee(value);
    let near = |result: u32, expected: f32| (trans.SPTieee(result) - expected).abs() <= 1e-5 * expected.abs().max(1.0);

    // Conversions to and from IEEE single precision.
    ensure!(trans.SPFieee(1.0) == ONE && trans.SPFieee(0.0) == 0 && trans.SPFieee(-1.0) == 0x8000_00c1);
    ensure!(trans.SPFieee(3.0) == 0xc000_0042 && trans.SPFieee(0.5) == 0x8000_0040);
    ensure!(trans.SPTieee(ONE) == 1.0 && trans.SPTieee(0) == 0.0 && trans.SPTieee(0xa000_00c2) == -2.5);
    for value in [1.0f32, -1.0, 0.25, 1234.5, -0.001953125, 16777215.0, 3.0e10, -7.5e-10] {
        ensure!(trans.SPTieee(trans.SPFieee(value)) == value);
    }

    // Each function at a point whose value is known.
    // SAFETY: every argument is a valid fast floating point number, none of
    // them near the ends of the range, and the cosine has somewhere to go.
    unsafe {
        ensure!(near(trans.SPSin(ffp(0.5)), 0.479_425_54) && trans.SPSin(0) == 0);
        ensure!(near(trans.SPCos(ffp(0.5)), 0.877_582_56) && near(trans.SPCos(0), 1.0));
        ensure!(near(trans.SPTan(ffp(0.5)), 0.546_302_5));
        let mut cosine = 0u32;
        let sine = trans.SPSincos(&mut cosine, ffp(2.0));
        if !near(sine, 0.909_297_4) || !near(cosine, -0.416_146_84) {
            return Err(format!("line {}: SPSincos(2) gave {:#010x} ({}) and {:#010x} ({})", line!(), sine, trans.SPTieee(sine), cosine, trans.SPTieee(cosine)));
        }
        ensure!(near(trans.SPAtan(ONE), 0.785_398_16));
        ensure!(near(trans.SPAsin(ffp(0.5)), 0.523_598_8) && near(trans.SPAcos(ffp(0.5)), 1.047_197_6));
        ensure!(near(trans.SPSinh(ONE), 1.175_201_2) && near(trans.SPCosh(ONE), 1.543_080_6));
        ensure!(near(trans.SPTanh(ONE), 0.761_594_16));
        ensure!(near(trans.SPExp(ONE), 2.718_281_8) && near(trans.SPExp(0), 1.0));
        ensure!(near(trans.SPLog(ffp(10.0)), 2.302_585_1) && near(trans.SPLog(ONE), 0.0));
        ensure!(near(trans.SPLog10(ffp(1000.0)), 3.0));
        ensure!(near(trans.SPSqrt(ffp(2.0)), 1.414_213_5) && near(trans.SPSqrt(ffp(144.0)), 12.0));
        // SPPow raises its second argument to its first.
        ensure!(near(trans.SPPow(ffp(10.0), ffp(2.0)), 1024.0) && near(trans.SPPow(ffp(0.5), ffp(9.0)), 3.0));
        ensure!(near(trans.SPPow(ffp(-2.0), ffp(4.0)), 0.0625));
    }

    // The conversions, which are safe, take every value and bit pattern:
    // NaN, infinities, denormals, numbers out of range, and patterns that
    // are no fast floating point number.
    let mut sum = 0u32;
    for value in super::mathieeesingbas::VALUES {
        sum = sum.wrapping_add(trans.SPFieee(value));
    }
    for pattern in super::mathffp::PATTERNS {
        sum = sum.wrapping_add(trans.SPTieee(pattern).to_bits());
    }
    // Not checked here, because they end the program: a pattern that is not
    // a number given to the other vectors reached mathffp's SPDiv and trapped
    // (mathtrans 47, Kickstart 3.2), and SPPow(-1.0, 0x8000_0000) never
    // returned. Those vectors are `unsafe` for that reason.
    std::hint::black_box(sum);
    Ok(())
}
