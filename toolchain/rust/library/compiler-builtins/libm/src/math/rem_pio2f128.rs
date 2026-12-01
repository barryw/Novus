/*
 * Based on FreeBSD lib/msun/ld128/e_rem_pio2l.h.
 * ====================================================
 * Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
 * Copyright (c) 2008 Steven G. Kargl, David Schultz, Bruce D. Evans.
 * Developed at SunSoft, a Sun Microsystems, Inc. business.
 * Permission to use, copy, modify, and distribute this software is freely
 * granted, provided that this notice is preserved.
 * ====================================================
 */

use super::{rem_pio2_large::rem_pio2_large_f128, roundevenf128};

const BIAS: i32 = 16383;
const INVPIO2: f128 = 6.3661977236758134307553505349005747e-1_f128;
const PIO2_1: f128 = 1.5707963267948966192292994253909555e+0_f128;
const PIO2_1T: f128 = 2.0222662487959507323996846200947577e-21_f128;
const PIO2_2: f128 = 2.0222662487959507323994779168837751e-21_f128;
const PIO2_2T: f128 = 2.0670321098263988236496903051604844e-43_f128;
const PIO2_3: f128 = 2.0670321098263988236499468110329591e-43_f128;
const PIO2_3T: f128 = -2.5650587247459238361625433492959285e-65_f128;

#[inline]
fn exponent(x: f128) -> i32 {
    ((x.to_bits() >> 112) & 0x7fff) as i32
}

pub(crate) fn rem_pio2f128(x: f128, y: &mut [f128; 2]) -> i32 {
    let bits = x.to_bits();
    let exp = exponent(x);
    let high_fraction = ((bits >> 64) & 0x0000_ffff_ffff_ffff) as u64;

    if exp == 0x7fff {
        let nan = x - x;
        *y = [nan, nan];
        return 0;
    }
    if x.abs() <= core::f128::consts::FRAC_PI_4 {
        *y = [x, 0.0];
        return 0;
    }

    if exp < BIAS + 45 || (exp == BIAS + 45 && high_fraction < 0x921f_b544_42d1) {
        let nearest = roundevenf128(x * INVPIO2);
        let n = nearest as i64;
        let mut r = x - nearest * PIO2_1;
        let mut w = nearest * PIO2_1T;
        let mut y0 = r - w;
        let mut gap = exp - exponent(y0);
        if gap > 51 {
            let t = r;
            w = nearest * PIO2_2;
            r = t - w;
            w = nearest * PIO2_2T - ((t - r) - w);
            y0 = r - w;
            gap = exp - exponent(y0);
            if gap > 119 {
                let t = r;
                w = nearest * PIO2_3;
                r = t - w;
                w = nearest * PIO2_3T - ((t - r) - w);
                y0 = r - w;
            }
        }
        *y = [y0, (r - y0) - w];
        return n as i32;
    }

    let e0 = exp - BIAS - 23;
    let fraction = bits & ((1u128 << 112) - 1);
    let mut z = f128::from_bits(fraction | (((BIAS + 23) as u128) << 112));
    let mut tx = [0.0f64; 5];
    for part in &mut tx[..4] {
        let digit = z as i32;
        *part = digit as f64;
        z = (z - digit as f128) * 16_777_216.0f128;
    }
    tx[4] = z as f64;
    let mut nx = 5;
    while nx > 1 && tx[nx - 1] == 0.0 {
        nx -= 1;
    }
    let mut ty = [0.0f64; 3];
    let n = rem_pio2_large_f128(&tx[..nx], &mut ty, e0);
    let t = ty[2] as f128 + ty[1] as f128;
    let r = t + ty[0] as f128;
    let w = ty[0] as f128 - (r - t);
    if bits >> 127 != 0 {
        *y = [-r, -w];
        -n
    } else {
        *y = [r, w];
        n
    }
}
