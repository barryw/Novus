/*
 * Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
 * Developed at SunPro, a Sun Microsystems, Inc. business.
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
// Port of FreeBSD lib/msun/src/s_atanl.c, e_atan2l.c, and ld128/invtrig.c.

const ATAN_HI: [f128; 4] = [
    4.63647609000806116214256231461214397e-1_f128,
    7.85398163397448309615660845819875699e-1_f128,
    9.82793723247329067985710611014666038e-1_f128,
    1.57079632679489661923132169163975140e0_f128,
];
const ATAN_LO: [f128; 4] = [
    4.89509642257333492668618435220297706e-36_f128,
    2.16795253253094525619926100651083806e-35_f128,
    -2.31288434538183565909319952098066272e-35_f128,
    4.33590506506189051239852201302167613e-35_f128,
];
const PI_LO: f128 = 8.67181013012378102479704402604335225e-35_f128;
const AT: [f128; 24] = [
    3.33333333333333333333333333333333125e-1_f128,
    -1.99999999999999999999999999999180430e-1_f128,
    1.42857142857142857142857142125269827e-1_f128,
    -1.11111111111111111111110834490810169e-1_f128,
    9.09090909090909090908522355708623681e-2_f128,
    -7.69230769230769230696553844935357021e-2_f128,
    6.66666666666666660390096773046256096e-2_f128,
    -5.88235294117646671706582985209643694e-2_f128,
    5.26315789473666478515847092020327506e-2_f128,
    -4.76190476189855517021024424991436144e-2_f128,
    4.34782608678695085948531993458097026e-2_f128,
    -3.99999999632663469330634215991142368e-2_f128,
    3.70370363987423702891250829918659723e-2_f128,
    -3.44827496515048090726669907612335954e-2_f128,
    3.22579620681420149871973710852268528e-2_f128,
    -3.03020767654269261041647570626778067e-2_f128,
    2.85641979882534783223403715930946138e-2_f128,
    -2.69824879726738568189929461383741323e-2_f128,
    2.54194698498808542954187110873675769e-2_f128,
    -2.35083879708189059926183138130183215e-2_f128,
    2.04832358998165364349957325067131428e-2_f128,
    -1.54489555488544397858507248612362957e-2_f128,
    8.64492360989278761493037861575248038e-3_f128,
    -2.58521121597609872727919154569765469e-3_f128,
];

pub fn atanf128(x: f128) -> f128 {
    if x.is_nan() {
        return x + x;
    }
    let magnitude = x.abs();
    if magnitude >= f128::from_bits(((0x3fff + 113) as u128) << 112) {
        return (ATAN_HI[3] + ATAN_LO[3]).copysign(x);
    }
    if magnitude < f128::from_bits(((0x3fff - 56) as u128) << 112) {
        return x;
    }
    let (id, reduced) = if magnitude < 0.4375 {
        (None, magnitude)
    } else if magnitude < 0.6875 {
        (Some(0), (2.0 * magnitude - 1.0) / (2.0 + magnitude))
    } else if magnitude < 1.1875 {
        (Some(1), (magnitude - 1.0) / (magnitude + 1.0))
    } else if magnitude < 2.4375 {
        (Some(2), (magnitude - 1.5) / (1.0 + 1.5 * magnitude))
    } else {
        (Some(3), -1.0 / magnitude)
    };
    let square = reduced * reduced;
    let fourth = square * square;
    let mut even = AT[22];
    let mut odd = AT[23];
    for index in (0..11).rev() {
        even = AT[2 * index] + fourth * even;
        odd = AT[2 * index + 1] + fourth * odd;
    }
    let correction = square * even + fourth * odd;
    let result = match id {
        None => reduced - reduced * correction,
        Some(index) => ATAN_HI[index] - ((reduced * correction - ATAN_LO[index]) - reduced),
    };
    result.copysign(x)
}

pub fn atan2f128(y: f128, x: f128) -> f128 {
    if x.is_nan() || y.is_nan() {
        return x + y;
    }
    if x == 1.0 {
        return atanf128(y);
    }
    let negative_x = x.is_sign_negative();
    let negative_y = y.is_sign_negative();
    let pi = core::f128::consts::PI;
    let half_pi = ATAN_HI[3] + ATAN_LO[3];
    if y == 0.0 {
        return if negative_x { pi.copysign(y) } else { y };
    }
    if x == 0.0 {
        return half_pi.copysign(y);
    }
    if x.is_infinite() {
        if y.is_infinite() {
            let angle = if negative_x {
                1.5 * half_pi
            } else {
                0.5 * half_pi
            };
            return angle.copysign(y);
        }
        return if negative_x {
            pi.copysign(y)
        } else {
            0.0f128.copysign(y)
        };
    }
    if y.is_infinite() {
        return half_pi.copysign(y);
    }

    let exponent_x = ((x.to_bits() >> 112) & 0x7fff) as i32;
    let exponent_y = ((y.to_bits() >> 112) & 0x7fff) as i32;
    let difference = exponent_y - exponent_x;
    if difference > 115 {
        return half_pi.copysign(y);
    }
    let angle = if negative_x && difference < -115 {
        0.0
    } else {
        atanf128((y / x).abs())
    };
    if !negative_x {
        angle.copysign(y)
    } else if negative_y {
        (angle - PI_LO) - pi
    } else {
        pi - (angle - PI_LO)
    }
}
