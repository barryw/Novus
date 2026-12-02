/*
 * Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
 * Developed at SunSoft, a Sun Microsystems, Inc. business.
 * Permission to use, copy, modify, and distribute this software is freely
 * granted, provided that this notice is preserved.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 * Copyright (c) 2008 David Schultz <das@FreeBSD.ORG>
 * All rights reserved.
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 * 1. Redistributions of source code must retain this copyright notice,
 *    this list of conditions and the following disclaimer.
 * 2. Redistributions in binary form must reproduce this copyright notice,
 *    this list of conditions and the following disclaimer in documentation
 *    and/or other materials provided with the distribution.
 * THIS SOFTWARE IS PROVIDED BY THE AUTHOR AND CONTRIBUTORS ``AS IS'' AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
 * IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
 * ARE DISCLAIMED. IN NO EVENT SHALL THE AUTHOR OR CONTRIBUTORS BE LIABLE
 * FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
 * DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS
 * OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
 * HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
 * LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY
 * OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
 * SUCH DAMAGE.
 */
// Port of FreeBSD lib/msun/src/e_asinl.c, e_acosl.c, and ld128/invtrig.c.

const HALF_PI_HI: f128 = 1.57079632679489661923132169163975140e0_f128;
const HALF_PI_LO: f128 = 4.33590506506189051239852201302167613e-35_f128;
const QUARTER_PI_HI: f128 = 7.85398163397448309615660845819875699e-1_f128;
const P: [f128; 10] = [
    1.66666666666666666666666666666700314e-1_f128,
    -7.32816946414566252574527475428622708e-1_f128,
    1.34215708714992334609030036562143589e0_f128,
    -1.32483151677116409805070261790752040e0_f128,
    7.61206183613632558824485341162121989e-1_f128,
    -2.56165783329023486777386833928147375e-1_f128,
    4.80718586374448793411019434585413855e-2_f128,
    -4.42523267167024279410230886239774718e-3_f128,
    1.44551535183911458253205638280410064e-4_f128,
    -2.10558957916600254061591040482706179e-7_f128,
];
const Q: [f128; 9] = [
    -4.84690167848739751544716485245697428e0_f128,
    9.96619113536172610135016921140206980e0_f128,
    -1.13177895428973036660836798461641458e1_f128,
    7.74004374389488266169304117714658761e0_f128,
    -3.25871986053534084709023539900339905e0_f128,
    8.27830318881232209752469022352928864e-1_f128,
    -1.18768052702942805423330715206348004e-1_f128,
    8.32600764660522313269101537926539470e-3_f128,
    -1.99407384882605586705979504567947007e-4_f128,
];

fn remainder(t: f128) -> f128 {
    let mut numerator = P[9];
    for index in (0..9).rev() {
        numerator = P[index] + t * numerator;
    }
    let mut denominator = Q[8];
    for index in (0..8).rev() {
        denominator = Q[index] + t * denominator;
    }
    t * numerator / (1.0 + t * denominator)
}

pub fn asinf128(x: f128) -> f128 {
    if x.is_nan() {
        return x + x;
    }
    let magnitude = x.abs();
    if magnitude == 1.0 {
        return x * HALF_PI_HI + x * HALF_PI_LO;
    }
    if magnitude > 1.0 {
        return f128::NAN;
    }
    if magnitude < 0.5 {
        if magnitude < f128::from_bits(((0x3fff - 56) as u128) << 112) {
            return x;
        }
        return x + x * remainder(x * x);
    }

    let t = (1.0 - magnitude) * 0.5;
    let s = t.sqrt();
    let r = remainder(t);
    let result = if magnitude >= 0.95 {
        HALF_PI_HI - (2.0 * (s + s * r) - HALF_PI_LO)
    } else {
        let w = f128::from_bits(s.to_bits() & !((1u128 << 64) - 1));
        let c = (t - w * w) / (s + w);
        let p = 2.0 * s * r - (HALF_PI_LO - 2.0 * c);
        let q = QUARTER_PI_HI - 2.0 * w;
        QUARTER_PI_HI - (p - q)
    };
    result.copysign(x)
}

pub fn acosf128(x: f128) -> f128 {
    if x.is_nan() {
        return x + x;
    }
    if x == 1.0 {
        return 0.0;
    }
    if x == -1.0 {
        return core::f128::consts::PI;
    }
    let magnitude = x.abs();
    if magnitude > 1.0 {
        return f128::NAN;
    }
    if magnitude < 0.5 {
        if magnitude < f128::from_bits(((0x3fff - 113) as u128) << 112) {
            return HALF_PI_HI + HALF_PI_LO;
        }
        let r = remainder(x * x);
        return HALF_PI_HI - (x - (HALF_PI_LO - x * r));
    }
    if x < 0.0 {
        let z = (1.0 + x) * 0.5;
        let s = z.sqrt();
        let r = remainder(z);
        let w = r * s - HALF_PI_LO;
        return core::f128::consts::PI - 2.0 * (s + w);
    }
    let z = (1.0 - x) * 0.5;
    let s = z.sqrt();
    let split = f128::from_bits(s.to_bits() & !((1u128 << 64) - 1));
    let correction = (z - split * split) / (s + split);
    let r = remainder(z);
    2.0 * (split + (r * s + correction))
}
