//! mathieeedoubtrans.library: IEEE double precision transcendental
//! functions, on disk.

use amiga_sys::Mathieeedoubtrans;

pub fn check() -> crate::Check {
    let Ok(trans) = Mathieeedoubtrans::open(37) else {
        println!("ndk: mathieeedoubtrans skipped");
        return Ok(());
    };
    super::mathieeesingbas::report("mathieeedoubtrans", trans.as_raw().cast());
    let near = |result: f64, expected: f64| (result - expected).abs() <= 1e-12 * expected.abs().max(1.0);
    ensure!(near(trans.IEEEDPSin(0.5), 0.479_425_538_604_203) && trans.IEEEDPSin(0.0) == 0.0);
    ensure!(near(trans.IEEEDPCos(0.5), 0.877_582_561_890_372_7) && near(trans.IEEEDPCos(0.0), 1.0));
    ensure!(near(trans.IEEEDPTan(0.5), 0.546_302_489_843_790_5));
    let mut cosine = 0.0;
    ensure!(near(trans.IEEEDPSincos(&mut cosine, 2.0), 0.909_297_426_825_681_7) && near(cosine, -0.416_146_836_547_142_4));
    ensure!(near(trans.IEEEDPAtan(1.0), core::f64::consts::FRAC_PI_4));
    ensure!(near(trans.IEEEDPAsin(0.5), 0.523_598_775_598_298_9) && near(trans.IEEEDPAcos(0.5), 1.047_197_551_196_597_7));
    ensure!(near(trans.IEEEDPSinh(1.0), 1.175_201_193_643_801_4) && near(trans.IEEEDPCosh(1.0), 1.543_080_634_815_243_7));
    ensure!(near(trans.IEEEDPTanh(1.0), 0.761_594_155_955_764_9));
    ensure!(near(trans.IEEEDPExp(1.0), core::f64::consts::E) && near(trans.IEEEDPExp(0.0), 1.0));
    ensure!(near(trans.IEEEDPLog(10.0), core::f64::consts::LN_10) && near(trans.IEEEDPLog(1.0), 0.0));
    ensure!(near(trans.IEEEDPLog10(1000.0), 3.0));
    ensure!(near(trans.IEEEDPSqrt(2.0), core::f64::consts::SQRT_2) && near(trans.IEEEDPSqrt(144.0), 12.0));
    // IEEEDPPow raises its second argument to its first.
    ensure!(near(trans.IEEEDPPow(10.0, 2.0), 1024.0) && near(trans.IEEEDPPow(0.5, 9.0), 3.0));
    ensure!(trans.IEEEDPFieee(1.25) == 1.25 && trans.IEEEDPFieee(-0.1f32) == f64::from(-0.1f32));
    ensure!(trans.IEEEDPTieee(-7.5) == -7.5 && trans.IEEEDPTieee(0.1) == 0.1f32);

    // Invalid arguments, poles, overflow, infinities, NaN and denormals:
    // every vector returns.
    let mut sum = 0u64;
    for left in super::mathieeedoubbas::VALUES {
        for result in [
            trans.IEEEDPAtan(left), trans.IEEEDPSin(left), trans.IEEEDPCos(left), trans.IEEEDPTan(left),
            trans.IEEEDPSinh(left), trans.IEEEDPCosh(left), trans.IEEEDPTanh(left), trans.IEEEDPExp(left),
            trans.IEEEDPLog(left), trans.IEEEDPSqrt(left), trans.IEEEDPAsin(left), trans.IEEEDPAcos(left),
            trans.IEEEDPLog10(left),
        ] {
            sum = sum.wrapping_add(result.to_bits());
        }
        sum = sum.wrapping_add(u64::from(trans.IEEEDPTieee(left).to_bits()));
        let mut cosine = 0.0;
        sum = sum.wrapping_add(trans.IEEEDPSincos(&mut cosine, left).to_bits()).wrapping_add(cosine.to_bits());
        for right in super::mathieeedoubbas::VALUES {
            sum = sum.wrapping_add(trans.IEEEDPPow(left, right).to_bits());
        }
    }
    for single in super::mathieeesingbas::VALUES {
        sum = sum.wrapping_add(trans.IEEEDPFieee(single).to_bits());
    }
    // The checksum differs between the software and the FPU code path.
    println!("  sweep checksum {sum:#x}");
    Ok(())
}
