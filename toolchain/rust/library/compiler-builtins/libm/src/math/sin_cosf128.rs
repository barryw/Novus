/*-
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * Based on FreeBSD lib/msun/src/s_sinl.c.
 * Copyright (c) 2007 Steven G. Kargl
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions
 * are met:
 * 1. Redistributions of source code must retain the above copyright
 *    notice unmodified, this list of conditions, and the following
 *    disclaimer.
 * 2. Redistributions in binary form must reproduce the above copyright
 *    notice, this list of conditions and the following disclaimer in the
 *    documentation and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY EXPRESS OR
 * IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES
 * OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
 * IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT,
 * INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
 * NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
 * DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
 * THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
 * THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

/*
 * Based on FreeBSD lib/msun/ld128/k_sinl.c and k_cosl.c.
 * Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
 * Copyright (c) 2008 Steven G. Kargl, David Schultz, Bruce D. Evans.
 * Developed at SunSoft, a Sun Microsystems, Inc. business.
 * Permission to use, copy, modify, and distribute this software is freely
 * granted, provided that this notice is preserved.
 */

use super::rem_pio2f128::rem_pio2f128;

fn kernel_sin(x: f128, y: f128, reduced: bool) -> f128 {
    const S1: f128 = -0.16666666666666666666666666666666666606732416116558_f128;
    const S2: f128 = 0.0083333333333333333333333333333331135404851288270047_f128;
    const S3: f128 = -0.00019841269841269841269841269839935785325638310428717_f128;
    const S4: f128 = 0.27557319223985890652557316053039946268333231205686e-5_f128;
    const S5: f128 = -0.25052108385441718775048214826384312253862930064745e-7_f128;
    const S6: f128 = 0.16059043836821614596571832194524392581082444805729e-9_f128;
    const S7: f128 = -0.76471637318198151807063387954939213287488216303768e-12_f128;
    const S8: f128 = 0.28114572543451292625024967174638477283187397621303e-14_f128;
    const S9: f64 = -0.82206352458348947812512122163446202498005154296863e-17;
    const S10: f64 = 0.19572940011906109418080609928334380560135358385256e-19;
    const S11: f64 = -0.38680813379701966970673724299207480965452616911420e-22;
    const S12: f64 = 0.64038150078671872796678569586315881020659912139412e-25;

    let z = x * x;
    let v = z * x;
    let mut r = S12 as f128;
    r = S11 as f128 + z * r;
    r = S10 as f128 + z * r;
    r = S9 as f128 + z * r;
    r = S8 + z * r;
    r = S7 + z * r;
    r = S6 + z * r;
    r = S5 + z * r;
    r = S4 + z * r;
    r = S3 + z * r;
    r = S2 + z * r;
    if reduced {
        x - ((z * (0.5f128 * y - v * r) - y) - v * S1)
    } else {
        x + v * (S1 + z * r)
    }
}

fn kernel_cos(x: f128, y: f128) -> f128 {
    const C1: f128 = 4.16666666666666666666666666666666667e-2_f128;
    const C2: f128 = -1.38888888888888888888888888888888834e-3_f128;
    const C3: f128 = 2.48015873015873015873015873015446795e-5_f128;
    const C4: f128 = -2.75573192239858906525573190949988493e-7_f128;
    const C5: f128 = 2.08767569878680989792098886701451072e-9_f128;
    const C6: f128 = -1.14707455977297247136657111139971865e-11_f128;
    const C7: f128 = 4.77947733238738518870113294139830239e-14_f128;
    const C8: f128 = -1.56192069685858079920640872925306403e-16_f128;
    const C9: f128 = 4.11031762320473354032038893429515732e-19_f128;
    const C10: f128 = -8.89679121027589608738005163931958096e-22_f128;
    const C11: f128 = 1.61171797801314301767074036661901531e-24_f128;
    const C12: f128 = -2.46748624357670948912574279501044295e-27_f128;

    let z = x * x;
    let mut r = C12;
    r = C11 + z * r;
    r = C10 + z * r;
    r = C9 + z * r;
    r = C8 + z * r;
    r = C7 + z * r;
    r = C6 + z * r;
    r = C5 + z * r;
    r = C4 + z * r;
    r = C3 + z * r;
    r = C2 + z * r;
    r = z * (C1 + z * r);
    let hz = 0.5f128 * z;
    let w = 1.0f128 - hz;
    w + (((1.0f128 - w) - hz) + (z * r - x * y))
}

pub fn sinf128(x: f128) -> f128 {
    let exp = ((x.to_bits() >> 112) & 0x7fff) as u16;
    if exp == 0 {
        return x;
    }
    if exp == 0x7fff {
        return x - x;
    }
    if x.abs() <= core::f128::consts::FRAC_PI_4 {
        return kernel_sin(x, 0.0, false);
    }
    let mut remainder = [0.0f128; 2];
    let quadrant = rem_pio2f128(x, &mut remainder);
    let [hi, lo] = remainder;
    match quadrant & 3 {
        0 => kernel_sin(hi, lo, true),
        1 => kernel_cos(hi, lo),
        2 => -kernel_sin(hi, lo, true),
        _ => -kernel_cos(hi, lo),
    }
}

pub fn cosf128(x: f128) -> f128 {
    let exp = ((x.to_bits() >> 112) & 0x7fff) as u16;
    if exp == 0 {
        return 1.0;
    }
    if exp == 0x7fff {
        return x - x;
    }
    if x.abs() <= core::f128::consts::FRAC_PI_4 {
        return kernel_cos(x, 0.0);
    }
    let mut remainder = [0.0f128; 2];
    let quadrant = rem_pio2f128(x, &mut remainder);
    let [hi, lo] = remainder;
    match quadrant & 3 {
        0 => kernel_cos(hi, lo),
        1 => -kernel_sin(hi, lo, true),
        2 => -kernel_cos(hi, lo),
        _ => kernel_sin(hi, lo, true),
    }
}
