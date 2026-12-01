/*-
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * Based on FreeBSD lib/msun/src/s_tanl.c.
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
 * Based on FreeBSD lib/msun/ld128/k_tanl.c.
 * Copyright 2004 Sun Microsystems, Inc. All Rights Reserved.
 * Copyright (c) 2008 Steven G. Kargl, David Schultz, Bruce D. Evans.
 * Permission to use, copy, modify, and distribute this software is freely
 * granted, provided that this notice is preserved.
 */

use super::rem_pio2f128::rem_pio2f128;

fn kernel_tan(mut x: f128, mut y: f128, reciprocal: bool) -> f128 {
    const T3: f128 = f128::from_bits(0x3ffd5555555555555555555555555553);
    const T5: f128 = f128::from_bits(0x3ffc1111111111111111111111111eb5);
    const T7: f128 = f128::from_bits(0x3ffaba1ba1ba1ba1ba1ba1ba1b694cd6);
    const T9: f128 = f128::from_bits(0x3ff9664f4882c10f9f32d6bbe09d8bcd);
    const T11: f128 = f128::from_bits(0x3ff8226e355e6c23c8f5b4f5762322ee);
    const T13: f128 = f128::from_bits(0x3ff6d6d3d0e157ddfb5fed8e84e27b37);
    const T15: f128 = f128::from_bits(0x3ff57da36452b75e2b5fce9ee7c2c92e);
    const T17: f128 = f128::from_bits(0x3ff4355824803674477dfcf726649efe);
    const T19: f128 = f128::from_bits(0x3ff2f57d7734d1656e0aceb716f614c2);
    const T21: f128 = f128::from_bits(0x3ff1967e18afcb180ed942dfdc518d6c);
    const T23: f128 = f128::from_bits(0x3ff0497d8eea21e95bc7e2aa79b9f2cd);
    const T25: f128 = f128::from_bits(0x3fef0b132d39f055c81be49eff7afd50);
    const T27: f128 = f128::from_bits(0x3fedb0f72d33eff7bfa2fbc1059d90b6);
    const T29: f128 = f128::from_bits(0x3fec5ef2daf21d1113df38d0fbc00267);
    const T31: f128 = f128::from_bits(0x3feb1c77d6eac0234988cdaa04c96626);
    const T33: f128 = f128::from_bits(0x3fe9cd2a5a292b180e0bdd701057dfe3);
    const T35: f128 = f128::from_bits(0x3fe875c7357d0298c01a31d0a6f7d518);
    const T37: f128 = f128::from_bits(0x3fe72f3190f4718a9a520f98f50081fc);
    const PIO4: f128 = f128::from_bits(0x3ffe921fb54442d18469898cc51701b8);
    const PIO4LO: f128 = f128::from_bits(0x3f8bcd129024e088a67cc74020bbea60);

    const T39: f64 = 0.000000028443389121318352;
    const T41: f64 = 0.000000011981013102001973;
    const T43: f64 = 0.0000000038303578044958070;
    const T45: f64 = 0.0000000034664378216909893;
    const T47: f64 = -0.0000000015090641701997785;
    const T49: f64 = 0.0000000029449552300483952;
    const T51: f64 = -0.0000000022006995706097711;
    const T53: f64 = 0.0000000015468200913196612;
    const T55: f64 = -0.00000000061311613386849674;
    const T57: f64 = 1.4912469681508012e-10;

    let sign = if x < 0.0 { -1.0f128 } else { 1.0f128 };
    let shifted = x.abs() >= 0.67434f128;
    if shifted {
        if x < 0.0 {
            x = -x;
            y = -y;
        }
        let z = PIO4 - x;
        let w = PIO4LO - y;
        x = z + w;
        y = 0.0;
    }

    let z = x * x;
    let w = z * z;
    let mut r = T57 as f128;
    r = T53 as f128 + w * r;
    r = T49 as f128 + w * r;
    r = T45 as f128 + w * r;
    r = T41 as f128 + w * r;
    r = T37 + w * r;
    r = T33 + w * r;
    r = T29 + w * r;
    r = T25 + w * r;
    r = T21 + w * r;
    r = T17 + w * r;
    r = T13 + w * r;
    r = T9 + w * r;
    r = T5 + w * r;
    let mut v = T55 as f128;
    v = T51 as f128 + w * v;
    v = T47 as f128 + w * v;
    v = T43 as f128 + w * v;
    v = T39 as f128 + w * v;
    v = T35 + w * v;
    v = T31 + w * v;
    v = T27 + w * v;
    v = T23 + w * v;
    v = T19 + w * v;
    v = T15 + w * v;
    v = T11 + w * v;
    v = z * (T7 + w * v);
    let s = z * x;
    let mut r = y + z * (s * (r + v) + y);
    r += T3 * s;
    let w = x + r;
    if shifted {
        let v = if reciprocal { -1.0f128 } else { 1.0f128 };
        return sign * (v - 2.0f128 * (x - (w * w / (w + v) - r)));
    }
    if !reciprocal {
        return w;
    }
    let z = w + 4294967296.0f128 - 4294967296.0f128;
    let v = r - (z - x);
    let a = -1.0f128 / w;
    let t = a + 4294967296.0f128 - 4294967296.0f128;
    let s = 1.0f128 + t * z;
    t + a * (s + t * v)
}

pub fn tanf128(x: f128) -> f128 {
    let exp = ((x.to_bits() >> 112) & 0x7fff) as u16;
    if exp == 0 {
        return x;
    }
    if exp == 0x7fff {
        return x - x;
    }
    if x.abs() < core::f128::consts::FRAC_PI_4 {
        return kernel_tan(x, 0.0, false);
    }
    let mut remainder = [0.0f128; 2];
    let quadrant = rem_pio2f128(x, &mut remainder);
    kernel_tan(remainder[0], remainder[1], quadrant & 1 != 0)
}
