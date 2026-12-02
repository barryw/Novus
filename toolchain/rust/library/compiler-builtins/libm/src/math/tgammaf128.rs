/*
 * Copyright (c) 2006-2024, Arm Limited.
 * SPDX-License-Identifier: MIT OR Apache-2.0 WITH LLVM-exception
 */
// Port of contrib/arm-optimized-routines/math/tgamma128.c for IEEE binary128.

use super::expf128::expf128;
use super::lgammaf128::sin_pi_negative;
use super::powf128::powf128;
include!("tgammaf128_coeffs.rs");

fn polynomial<const N: usize>(coefficients: &[f128; N], x: f128) -> f128 {
    let mut result = coefficients[N - 1];
    for index in (0..N - 1).rev() {
        result = result * x + coefficients[index];
    }
    result
}

fn large(x: f128, negative: bool, adjustment: f128) -> f128 {
    let factor = polynomial(&COEFFS_LARGE, 1.0 / x);
    let power_half = powf128(x, (x - 0.5) * 0.5);
    let exponential = expf128(-(x - 0.5));
    if negative {
        let result = 1.0 / ((exponential * power_half) * (x * adjustment) * factor);
        result / power_half
    } else {
        (exponential * power_half) * power_half * factor
    }
}

fn central(x: f128) -> f128 {
    let distance = (x - MIN_X_HI) - MIN_X_LO;
    let correction = if distance < 0.0 {
        polynomial(&COEFFS_CENTRAL_NEG, -distance)
    } else {
        polynomial(&COEFFS_CENTRAL_POS, distance)
    };
    (MIN_Y_LO + correction * (distance * distance)) + MIN_Y_HI
}

pub fn tgammaf128(mut x: f128) -> f128 {
    if x.is_nan() {
        return x + x;
    }
    if x == 0.0 {
        return 1.0 / x;
    }
    if x.is_infinite() {
        return if x.is_sign_negative() { f128::NAN } else { x };
    }

    let negative = x.is_sign_negative();
    let adjustment = if negative {
        // sin(pi*x)/pi is x to binary128 precision sufficiently close to zero.
        let sine = if x.abs() < f128::from_bits(((0x3fff - 58) as u128) << 112) {
            x
        } else {
            sin_pi_negative(x) / core::f128::consts::PI
        };
        if sine == 0.0 {
            return f128::NAN;
        }
        x = -x;
        sine
    } else {
        0.0
    };

    let exponent_bits = ((x.to_bits() >> 112) & 0x7fff) as i32;
    let exponent = if exponent_bits == 0 {
        -16384
    } else {
        exponent_bits - 0x3fff
    };
    if exponent >= 11 {
        return if negative {
            0.0_f128.copysign(adjustment)
        } else {
            f128::INFINITY
        };
    }
    if exponent >= 3 {
        if !negative && x > MAX_X {
            return f128::INFINITY;
        }
        return large(x, negative, adjustment);
    }
    if exponent < -113 {
        return if negative { 1.0 / adjustment } else { 1.0 / x };
    }
    if exponent < -5 {
        let value = polynomial(&COEFFS_TINY, x);
        return if negative {
            value / adjustment
        } else {
            1.0 / (value * x)
        };
    }

    let gamma = if exponent == 0 {
        central(x)
    } else if exponent < 0 {
        central(1.0 + x) / x
    } else {
        let integer = x as i32;
        let multiplier = if integer == 2 {
            x - 1.0
        } else {
            let t = x - (integer as f128 + 0.5);
            match integer {
                3 => 3.75 + t * (4.0 + t),
                4 => 13.125 + t * (17.75 + t * (7.5 + t)),
                5 => 59.0625 + t * (93.0 + t * (51.5 + t * (12.0 + t))),
                6 => 324.84375 + t * (570.5625 + t * (376.25 + t * (117.5 + t * (17.5 + t)))),
                7 => {
                    2111.484375
                        + t * (4033.5
                            + t * (3016.1875 + t * (1140.0 + t * (231.25 + t * (24.0 + t)))))
                }
                _ => unreachable!(),
            }
        };
        central(x - (integer - 1) as f128) * multiplier
    };
    if negative {
        1.0 / (gamma * x * adjustment)
    } else {
        gamma
    }
}
