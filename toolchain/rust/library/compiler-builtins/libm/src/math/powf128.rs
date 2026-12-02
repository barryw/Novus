/*-
 * Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
 * Developed at SunPro, a Sun Microsystems, Inc. business.
 * Permission to use, copy, modify, and distribute this software is freely
 * granted, provided that this notice is preserved.
 * Copyright (c) 2008 Stephen L. Moshier <steve@moshier.net>
 * Permission to use, copy, modify, and distribute this software for any
 * purpose with or without fee is hereby granted, provided that the above
 * copyright notice and this permission notice appear in all copies.
 * THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
 * WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
 * MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
 * ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
 * WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
 * ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
 * OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
 */
// Port of FreeBSD lib/msun/ld128/e_powl.c for IEEE binary128.

use super::{floor::floorf128, scalbn::scalbnf128, sqrt::sqrtf128};

const BP: [f128; 2] = [1.0, 1.5];
const DP_H: [f128; 2] = [0.0, 5.8496250072115607565592654282227158546448e-1_f128];
const DP_L: [f128; 2] = [0.0, 1.0579781240112554492329533686862998106046e-16_f128];
const LN: [f128; 5] = [
    -3.0779177200290054398792536829702930623200e1_f128,
    6.5135778082209159921251824580292116201640e1_f128,
    -4.6312921812152436921591152809994014413540e1_f128,
    1.2510208195629420304615674658258363295208e1_f128,
    -9.9266909031921425609179910128531667336670e-1_f128,
];
const LD: [f128; 5] = [
    -5.129862866715009066465422805058933131960e1_f128,
    1.452015077564081884387441590064272782044e2_f128,
    -1.524043275549860505277434040464085593165e2_f128,
    7.236063513651544224319663428634139768808e1_f128,
    -1.494198912340228235853027849917095580053e1_f128,
];
const PN: [f128; 5] = [
    5.081801691915377692446852383385968225675e8_f128,
    9.360895299872484512023336636427675327355e6_f128,
    4.213701282274196030811629773097579432957e4_f128,
    5.201006511142748908655720086041570288182e1_f128,
    9.088368420359444263703202925095675982530e-3_f128,
];
const PD: [f128; 4] = [
    3.049081015149226615468111430031590411682e9_f128,
    1.069833887183886839966085436512368982758e8_f128,
    8.259257717868875207333991924545445705394e5_f128,
    1.872583833284143212651746812884298360922e3_f128,
];
const LG2: f128 = 6.9314718055994530941723212145817656807550e-1_f128;
const LG2_H: f128 = 6.9314718055994528622676398299518041312695e-1_f128;
const LG2_L: f128 = 2.3190468138462996154948554638754786504121e-17_f128;
const OVT: f128 = 8.0085662595372944372e-17_f128;
const CP: f128 = 9.6179669392597560490661645400126142495110e-1_f128;
const CP_H: f128 = 9.6179669392597555432899980587535537779331e-1_f128;
const CP_L: f128 = 5.0577616648125906047157785230014751039424e-17_f128;

#[inline]
fn high_word(x: f128) -> u32 {
    (x.to_bits() >> 96) as u32
}

#[inline]
fn with_high_word(x: f128, word: u32) -> f128 {
    f128::from_bits((x.to_bits() & ((1u128 << 96) - 1)) | ((word as u128) << 96))
}

#[inline]
fn high_part(x: f128) -> f128 {
    f128::from_bits(x.to_bits() & !((1u128 << 59) - 1))
}

pub fn powf128(x: f128, y: f128) -> f128 {
    if y == 0.0 || x == 1.0 || (x == -1.0 && y.is_infinite()) {
        return 1.0;
    }
    if x.is_nan() || y.is_nan() {
        return x + y;
    }

    let mut ax = x.abs();
    let mut ix = high_word(ax);
    let iy = high_word(y.abs());
    let y_is_integer = if x.is_sign_negative() {
        if y.abs() >= f128::from_bits(((0x3fff + 113) as u128) << 112) {
            2
        } else if y.abs() >= 1.0 && floorf128(y) == y {
            if floorf128(0.5 * y) == 0.5 * y { 2 } else { 1 }
        } else {
            0
        }
    } else {
        0
    };

    if y.is_infinite() {
        return if (ax > 1.0) == y.is_sign_positive() {
            f128::INFINITY
        } else {
            0.0
        };
    }
    if y == 1.0 {
        return x;
    }
    if y == -1.0 {
        return 1.0 / x;
    }
    if y == 2.0 {
        return x * x;
    }
    if y == 0.5 && !x.is_sign_negative() {
        return sqrtf128(x);
    }
    if ax == 0.0 || ax.is_infinite() || ax == 1.0 {
        let mut result = if y.is_sign_negative() { 1.0 / ax } else { ax };
        if x.is_sign_negative() {
            if ax == 1.0 && y_is_integer == 0 {
                return f128::NAN;
            }
            if y_is_integer == 1 {
                result = -result;
            }
        }
        return result;
    }
    if x.is_sign_negative() && y_is_integer == 0 {
        return f128::NAN;
    }

    if iy > 0x401d654b {
        if iy > 0x407d654b {
            if ix <= 0x3ffeffff {
                return if y.is_sign_negative() {
                    f128::INFINITY
                } else {
                    0.0
                };
            }
            if ix >= 0x3fff0000 {
                return if y.is_sign_positive() {
                    f128::INFINITY
                } else {
                    0.0
                };
            }
        }
        if ix < 0x3ffeffff {
            return if y.is_sign_negative() {
                f128::INFINITY
            } else {
                0.0
            };
        }
        if ix > 0x3fff0000 {
            return if y.is_sign_positive() {
                f128::INFINITY
            } else {
                0.0
            };
        }
    }

    let mut exponent = 0;
    if ix < 0x00010000 {
        ax *= f128::from_bits(((0x3fff + 113) as u128) << 112);
        exponent -= 113;
        ix = high_word(ax);
    }
    exponent += ((ix >> 16) as i32) - 0x3fff;
    let fraction = ix & 0xffff;
    ix = fraction | 0x3fff0000;
    let k = if fraction <= 0x3988 {
        0
    } else if fraction < 0xbb67 {
        1
    } else {
        exponent += 1;
        ix -= 0x00010000;
        0
    };
    ax = with_high_word(ax, ix);

    let u = ax - BP[k];
    let v = 1.0 / (ax + BP[k]);
    let s = u * v;
    let s_h = high_part(s);
    let t_h = high_part(ax + BP[k]);
    let t_l = ax - (t_h - BP[k]);
    let s_l = v * ((u - s_h * t_h) - s_h * t_l);
    let s2 = s * s;
    let num = LN[0] + s2 * (LN[1] + s2 * (LN[2] + s2 * (LN[3] + s2 * LN[4])));
    let den = LD[0] + s2 * (LD[1] + s2 * (LD[2] + s2 * (LD[3] + s2 * (LD[4] + s2))));
    let mut r = s2 * s2 * num / den;
    r += s_l * (s_h + s);
    let s2 = s_h * s_h;
    let t_h = high_part(3.0 + s2 + r);
    let t_l = r - ((t_h - 3.0) - s2);
    let u = s_h * t_h;
    let v = s_l * t_h + t_l * s;
    let p_h = high_part(u + v);
    let p_l = v - (p_h - u);
    let z_h = CP_H * p_h;
    let z_l = CP_L * p_h + p_l * CP + DP_L[k];
    let t = exponent as f128;
    let t1 = high_part(z_h + z_l + DP_H[k] + t);
    let t2 = z_l - (((t1 - t) - DP_H[k]) - z_h);
    let sign = if x.is_sign_negative() && y_is_integer == 1 {
        -1.0
    } else {
        1.0
    };

    let y_hi = high_part(y);
    let mut p_h = y_hi * t1;
    let p_l = (y - y_hi) * t1 + y * t2;
    let z = p_l + p_h;
    let j = high_word(z) as i32;
    if j >= 0x400d0000 {
        if z != 16384.0 || p_l + OVT > z - p_h {
            return sign * f128::INFINITY;
        }
    } else if (j & 0x7fffffff) >= 0x400d01b9 {
        if z != -16495.0 || p_l <= z - p_h {
            return sign * 0.0;
        }
    }

    let mut scale = 0;
    if (j & 0x7fffffff) > 0x3ffe0000 {
        scale = floorf128(z + 0.5) as i32;
        p_h -= scale as f128;
    }
    let t = high_part(p_l + p_h);
    let u = t * LG2_H;
    let v = (p_l - (t - p_h)) * LG2 + t * LG2_L;
    let z = u + v;
    let w = v - (z - u);
    let square = z * z;
    let num = PN[0] + square * (PN[1] + square * (PN[2] + square * (PN[3] + square * PN[4])));
    let den = PD[0] + square * (PD[1] + square * (PD[2] + square * (PD[3] + square)));
    let t1 = z - square * num / den;
    let r = z * t1 / (t1 - 2.0) - (w + z * w);
    let mut result = 1.0 - (r - z);
    let adjusted = (high_word(result) as i32) + (scale << 16);
    if (adjusted >> 16) <= 0 {
        result = scalbnf128(result, scale);
    } else {
        result = with_high_word(result, adjusted as u32);
    }
    sign * result
}
