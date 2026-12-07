//! mathieeesingtrans.library: IEEE single precision transcendental
//! functions, on disk.

use amiga_sys::Mathieeesingtrans;

pub fn check() -> crate::Check {
    let Ok(trans) = Mathieeesingtrans::open(37) else {
        println!("ndk: mathieeesingtrans skipped");
        return Ok(());
    };
    super::mathieeesingbas::report("mathieeesingtrans", trans.as_raw().cast());
    let near = |result: f32, expected: f32| (result - expected).abs() <= 2e-6 * expected.abs().max(1.0);
    ensure!(near(trans.IEEESPSin(0.5), 0.479_425_54) && trans.IEEESPSin(0.0) == 0.0);
    ensure!(near(trans.IEEESPCos(0.5), 0.877_582_56) && near(trans.IEEESPCos(0.0), 1.0));
    ensure!(near(trans.IEEESPTan(0.5), 0.546_302_5));
    let mut cosine = 0.0;
    ensure!(near(trans.IEEESPSincos(&mut cosine, 2.0), 0.909_297_4) && near(cosine, -0.416_146_84));
    ensure!(near(trans.IEEESPAtan(1.0), 0.785_398_16));
    ensure!(near(trans.IEEESPAsin(0.5), 0.523_598_8) && near(trans.IEEESPAcos(0.5), 1.047_197_6));
    ensure!(near(trans.IEEESPSinh(1.0), 1.175_201_2) && near(trans.IEEESPCosh(1.0), 1.543_080_6));
    ensure!(near(trans.IEEESPTanh(1.0), 0.761_594_16));
    ensure!(near(trans.IEEESPExp(1.0), 2.718_281_8) && near(trans.IEEESPExp(0.0), 1.0));
    ensure!(near(trans.IEEESPLog(10.0), 2.302_585_1) && near(trans.IEEESPLog(1.0), 0.0));
    ensure!(near(trans.IEEESPLog10(1000.0), 3.0));
    ensure!(near(trans.IEEESPSqrt(2.0), 1.414_213_5) && near(trans.IEEESPSqrt(144.0), 12.0));
    // IEEESPPow raises its second argument to its first.
    ensure!(near(trans.IEEESPPow(10.0, 2.0), 1024.0) && near(trans.IEEESPPow(0.5, 9.0), 3.0));
    // Both conversions return their argument.
    ensure!(trans.IEEESPTieee(1.25) == 1.25 && trans.IEEESPFieee(-7.5) == -7.5);

    // Invalid arguments, poles, overflow, infinities, NaN and denormals:
    // every vector returns.
    let mut sum = 0u32;
    for left in super::mathieeesingbas::VALUES {
        for result in [
            trans.IEEESPAtan(left), trans.IEEESPSin(left), trans.IEEESPCos(left), trans.IEEESPTan(left),
            trans.IEEESPSinh(left), trans.IEEESPCosh(left), trans.IEEESPTanh(left), trans.IEEESPExp(left),
            trans.IEEESPLog(left), trans.IEEESPSqrt(left), trans.IEEESPAsin(left), trans.IEEESPAcos(left),
            trans.IEEESPLog10(left), trans.IEEESPTieee(left), trans.IEEESPFieee(left),
        ] {
            sum = sum.wrapping_add(result.to_bits());
        }
        let mut cosine = 0.0;
        sum = sum.wrapping_add(trans.IEEESPSincos(&mut cosine, left).to_bits()).wrapping_add(cosine.to_bits());
        for right in super::mathieeesingbas::VALUES {
            sum = sum.wrapping_add(trans.IEEESPPow(left, right).to_bits());
        }
    }
    // The checksum differs between the software and the FPU code path.
    println!("  sweep checksum {sum:#x}");
    Ok(())
}
