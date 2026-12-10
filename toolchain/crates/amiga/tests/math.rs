//! `amiga::math`, checked on the host against 64-bit floating point.

use amiga::math::{Angle, Fixed, IntoFixed, atan2, cos, sin, sin_cos};

fn take(v: impl IntoFixed) -> Fixed {
    v.into_fixed()
}

#[test]
fn integer_literals_are_accepted() {
    assert_eq!(take(100), Fixed::from_num(100));
    assert_eq!(take(-3), Fixed::from_num(-3));
    assert_eq!(take(7u8), Fixed::from_num(7));
    assert_eq!(take(-7i8), Fixed::from_num(-7));
    assert_eq!(take(-300i16), Fixed::from_num(-300));
    assert_eq!(take(32_767u16), Fixed::from_num(32_767));
    assert_eq!(take(Fixed::from_bits(0x1_8000)), Fixed::from_bits(0x1_8000));
}

#[test]
fn u16_out_of_range_clamps() {
    assert_eq!(take(32_768u16), Fixed::MAX);
    assert_eq!(take(u16::MAX), Fixed::MAX);
}

#[test]
fn i32_out_of_range_clamps() {
    assert_eq!(take(40_000), Fixed::MAX);
    assert_eq!(take(-40_000), Fixed::MIN);
    assert_eq!(take(i32::MAX), Fixed::MAX);
    assert_eq!(take(i32::MIN), Fixed::MIN);
    assert_eq!(take(32_767), Fixed::from_num(32_767));
    assert_eq!(take(-32_768), Fixed::from_num(-32_768));
}

#[test]
fn angle_from_degrees() {
    assert_eq!(Angle::degrees(90), Angle::QUARTER);
    assert_eq!(Angle::degrees(-90), Angle::THREE_QUARTERS);
    assert_eq!(Angle::degrees(360), Angle::ZERO);
    assert_eq!(Angle::degrees(720), Angle::ZERO);
    assert_eq!(Angle::degrees(-1), Angle(65354)); // 359° is 65353.96 units
    assert_eq!(Angle::degrees(30), Angle(5461));
    assert_eq!(Angle::degrees(i32::MIN), Angle::degrees(i32::MIN.rem_euclid(360)));
    assert_eq!(Angle::degrees(i32::MAX), Angle::degrees(i32::MAX.rem_euclid(360)));
}

#[test]
fn angle_from_radians_wraps() {
    let near = |a: Angle, b: u16| (a.0.wrapping_sub(b) as i16).abs() <= 1;
    assert!(near(Angle::radians(Fixed::lit("3.14159265")), 32768));
    assert!(near(Angle::radians(Fixed::lit("-1.57079633")), 49152));
    // 100 radians is 15.9155 turns: the 0.9155 of a turn left over.
    assert!(near(Angle::radians(Fixed::from_num(100)), (0.915494309189533_f64 * 65536.0).round() as u16));
    let _ = Angle::radians(Fixed::MIN);
    let _ = Angle::radians(Fixed::MAX);
}

#[test]
fn angle_arithmetic_wraps() {
    assert_eq!(Angle(65000) + Angle(1000), Angle(464));
    assert_eq!(Angle(10) - Angle(20), Angle(65526));
    assert_eq!(-Angle::QUARTER, Angle::THREE_QUARTERS);
    let mut a = Angle(65535);
    a += Angle(2);
    assert_eq!(a, Angle(1));
    a -= Angle(2);
    assert_eq!(a, Angle(65535));
}

#[test]
fn sin_cos_exact_points() {
    assert_eq!(sin(Angle::ZERO), Fixed::ZERO);
    assert_eq!(sin(Angle::QUARTER), Fixed::ONE);
    assert_eq!(sin(Angle::HALF), Fixed::ZERO);
    assert_eq!(sin(Angle::THREE_QUARTERS), -Fixed::ONE);
    assert_eq!(cos(Angle::ZERO), Fixed::ONE);
    assert_eq!(cos(Angle::HALF), -Fixed::ONE);
}

#[test]
fn sin_and_cos_within_two_steps_at_every_angle() {
    for a in 0..=u16::MAX {
        let r = a as f64 * core::f64::consts::TAU / 65536.0;
        let s = sin(Angle(a)).to_bits() as f64 - r.sin() * 65536.0;
        let c = cos(Angle(a)).to_bits() as f64 - r.cos() * 65536.0;
        assert!(s.abs() <= 2.0 && c.abs() <= 2.0, "angle {a}: sin off {s}, cos off {c}");
        assert_eq!(sin_cos(Angle(a)), (sin(Angle(a)), cos(Angle(a))));
    }
}

/// How far `a` is from `want` radians, in angle units, the short way round.
fn off(a: Angle, want: f64) -> i32 {
    let tau = core::f64::consts::TAU;
    let want = (want.rem_euclid(tau) * 65536.0 / tau).round() as i64 as u16;
    (a.0.wrapping_sub(want) as i16) as i32
}

#[test]
fn atan2_axes_and_zero() {
    let f = Fixed::from_num;
    assert_eq!(atan2(f(0), f(0)), Angle::ZERO);
    assert_eq!(atan2(f(0), f(5)), Angle::ZERO);
    assert_eq!(atan2(f(5), f(0)), Angle::QUARTER);
    assert_eq!(atan2(f(0), f(-5)), Angle::HALF);
    assert_eq!(atan2(f(-5), f(0)), Angle::THREE_QUARTERS);
}

#[test]
fn atan2_within_two_units_on_a_grid() {
    for y in (-300..=300).step_by(7) {
        for x in (-300..=300).step_by(7) {
            if (x, y) == (0, 0) {
                continue;
            }
            let a = atan2(Fixed::from_num(y), Fixed::from_num(x));
            let e = off(a, (y as f64).atan2(x as f64));
            assert!(e.abs() <= 2, "atan2({y}, {x}) off by {e}");
        }
    }
}

#[test]
fn atan2_within_two_units_on_fractions() {
    // Small values, where only a few fraction bits carry the ratio.
    for y in (-70_000..=70_000).step_by(1_303) {
        for x in (-70_000..=70_000).step_by(1_201) {
            if (x, y) == (0, 0) {
                continue;
            }
            let a = atan2(Fixed::from_bits(y), Fixed::from_bits(x));
            let e = off(a, (y as f64).atan2(x as f64));
            assert!(e.abs() <= 2, "atan2 bits ({y}, {x}) off by {e}");
        }
    }
}

#[test]
fn atan2_extremes() {
    let tiny = Fixed::from_bits(1);
    for (y, x) in [
        (Fixed::MIN, Fixed::MIN),
        (Fixed::MAX, Fixed::MIN),
        (Fixed::MIN, Fixed::MAX),
        (Fixed::MAX, Fixed::MAX),
        (tiny, Fixed::MAX),
        (Fixed::MAX, tiny),
        (-tiny, -tiny),
        (Fixed::MIN, Fixed::ZERO),
        (Fixed::ZERO, Fixed::MIN),
    ] {
        let want = (y.to_bits() as f64).atan2(x.to_bits() as f64);
        assert!(off(atan2(y, x), want).abs() <= 2, "atan2({y}, {x})");
    }
}

#[test]
fn atan2_inverts_sin_cos() {
    for a in (0..=u16::MAX).step_by(97) {
        let back = atan2(sin(Angle(a)), cos(Angle(a)));
        assert!((back.0.wrapping_sub(a) as i16).abs() <= 3, "angle {a} came back as {}", back.0);
    }
}

#[test]
fn wide_integers_clamp() {
    assert_eq!(take(5u32), Fixed::from_num(5));
    assert_eq!(take(u32::MAX), Fixed::MAX);
    assert_eq!(take(-5i64), Fixed::from_num(-5));
    assert_eq!(take(i64::MIN), Fixed::MIN);
    assert_eq!(take(u64::MAX), Fixed::MAX);
    assert_eq!(take(7usize), Fixed::from_num(7));
    assert_eq!(take(usize::MAX), Fixed::MAX);
    assert_eq!(take(-7isize), Fixed::from_num(-7));
    assert_eq!(take(isize::MIN), Fixed::MIN);
}

#[test]
fn radians_round_to_the_nearest_unit() {
    assert_eq!(Angle::radians(Fixed::from_bits(-1)), Angle::ZERO);
    // Rounding adds at most half a unit; the 16.16 constant for 65,536 / 2π
    // adds at most 0.2118 at the largest inputs.
    for bits in (i32::MIN..=i32::MAX).step_by(9_973) {
        let exact = (bits as f64 / 65536.0 / core::f64::consts::TAU).rem_euclid(1.0) * 65536.0;
        let got = Angle::radians(Fixed::from_bits(bits)).0 as f64;
        let off = (got - exact + 32768.0).rem_euclid(65536.0) - 32768.0;
        assert!(off.abs() <= 0.712, "bits {bits}: got {got}, exact {exact}");
    }
}
