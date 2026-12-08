// Motorola fast floating point (FFP) ASCII conversions of amiga.lib: afp,
// fpa, arnd and dbf. Written from the Autodocs and checked bit for bit
// against amiga.lib on many inputs, including its truncations and the
// error results the Autodocs leave out. FFP: mantissa in bits 31..8 (top
// bit set unless zero), sign in bit 7, binary exponent + 64 in bits 6..0;
// zero is 0.

/// 10^19 down to 10^-28 as (e, m): 10^n = m / 2^32 * 2^e, `m` the 32-bit
/// mantissa rounded to nearest. amiga.lib truncates 10^-25 (…AE, not …AF);
/// kept, so that results stay the same bit for bit.
const POW10: [(i16, u32); 48] = [
    (64, 0x8AC72305), (60, 0xDE0B6B3A), (57, 0xB1A2BC2F), (54, 0x8E1BC9BF),
    (50, 0xE35FA932), (47, 0xB5E620F5), (44, 0x9184E72A), (40, 0xE8D4A510),
    (37, 0xBA43B740), (34, 0x9502F900), (30, 0xEE6B2800), (27, 0xBEBC2000),
    (24, 0x98968000), (20, 0xF4240000), (17, 0xC3500000), (14, 0x9C400000),
    (10, 0xFA000000), (7, 0xC8000000), (4, 0xA0000000), (1, 0x80000000),
    (-3, 0xCCCCCCCD), (-6, 0xA3D70A3D), (-9, 0x83126E98), (-13, 0xD1B71759),
    (-16, 0xA7C5AC47), (-19, 0x8637BD06), (-23, 0xD6BF94D6), (-26, 0xABCC7712),
    (-29, 0x89705F41), (-33, 0xDBE6FECF), (-36, 0xAFEBFF0C), (-39, 0x8CBCCC09),
    (-43, 0xE12E1342), (-46, 0xB424DC35), (-49, 0x901D7CF7), (-53, 0xE69594BF),
    (-56, 0xB877AA32), (-59, 0x9392EE8F), (-63, 0xEC1E4A7E), (-66, 0xBCE50865),
    (-69, 0x971DA050), (-73, 0xF1C90081), (-76, 0xC16D9A01), (-79, 0x9ABE14CD),
    (-83, 0xF79687AE), (-86, 0xC6120625), (-89, 0x9E74D1B8), (-93, 0xFD87B5F3),
];

/// Index of 10^0 in [`POW10`].
const ONE: usize = 19;

/// The largest FFP magnitude with the given sign: what overflow gives.
fn overflow(negative: bool) -> u32 {
    if negative { 0xFFFF_FFFF } else { 0xFFFF_FF7F }
}

/// `negative` `mant` * 10^`exp10` as FFP, rounded half up on the 25th bit.
fn decimal(negative: bool, exp10: i16, mant: u32) -> u32 {
    if mant == 0 {
        return 0;
    }
    if exp10 > 18 {
        return overflow(negative);
    }
    if exp10 < -28 {
        return 0;
    }
    let zeros = mant.leading_zeros();
    let (power_exp, power) = POW10[(ONE as isize - exp10 as isize) as usize];
    let mut exp = 32 - zeros as i32 + i32::from(power_exp);
    let mut m = ((u64::from(mant << zeros) * u64::from(power)) >> 32) as u32;
    if m & 0x8000_0000 == 0 {
        m <<= 1;
        exp -= 1;
    }
    let (rounded, carry) = m.overflowing_add(0x80);
    m = rounded;
    if carry {
        m = 0x8000_0000 | m >> 1;
        exp += 1;
    }
    if !(-64..=63).contains(&exp) {
        return if exp < 0 { 0 } else { overflow(negative) };
    }
    let byte = (exp + 64) as u32 | if negative { 0x80 } else { 0 };
    // A positive number with biased exponent 0 is too small: zero. amiga.lib
    // keeps the negative one.
    if byte == 0 { 0 } else { m & 0xFFFF_FF00 | byte }
}

/// `dbf`: the sign is bit 16 of `exp`, the base ten exponent its low 16 bits.
pub(crate) fn dbf(exp: u32, mant: u32) -> u32 {
    // ponytail: amiga.lib takes the sign from a negative `mant`, as below,
    // not from bit 16 the Autodoc names; both are honoured.
    let negative = exp & 0x1_0000 != 0 || (mant as i32) < 0;
    decimal(negative, exp as u16 as i16, if (mant as i32) < 0 { mant.wrapping_neg() } else { mant })
}

/// What a character of an FFP number is to `afp`.
enum Class {
    Sign,
    Digit(u32),
    Other,
}

fn class(byte: u8) -> Class {
    match byte {
        b'+' | b'-' => Class::Sign,
        b'0'..=b'9' => Class::Digit(u32::from(byte - b'0')),
        _ => Class::Other,
    }
}

/// `afp` of the bytes up to and including a NUL. On a syntax error the
/// result is, as in amiga.lib, the integer the digits before it made.
pub(crate) fn afp(text: &[u8]) -> u32 {
    let mut at = 0;
    let mut next = || {
        let byte = text.get(at).copied().unwrap_or(0);
        at += 1;
        byte
    };
    let (mut mant, mut exp10, mut negative) = (0u32, 0i16, false);
    // Appends a digit; false, and nothing appended, when it does not fit.
    let push = |mant: &mut u32, digit: u32| mant.checked_mul(10).and_then(|value| value.checked_add(digit)).map(|value| *mant = value).is_some();
    let mut byte = next();
    if let Class::Sign = class(byte) {
        negative = byte == b'-';
        byte = next();
    }
    // The mantissa: digits, a point, digits; one digit at least.
    if let Class::Digit(mut digit) = class(byte) {
        loop {
            if push(&mut mant, digit) {
                byte = next();
                match class(byte) {
                    Class::Digit(more) => digit = more,
                    _ => break,
                }
            } else {
                // Digits that do not fit scale the number; fraction digits
                // are then dropped.
                loop {
                    exp10 = exp10.wrapping_add(1);
                    byte = next();
                    if !matches!(class(byte), Class::Digit(_)) {
                        break;
                    }
                }
                if byte == b'.' {
                    byte = skip_digits(&mut next);
                }
                return exponent(byte, &mut next, negative, exp10, mant);
            }
        }
        if byte != b'.' {
            return exponent(byte, &mut next, negative, exp10, mant);
        }
        byte = next();
    } else if byte == b'.' {
        byte = next();
        if !matches!(class(byte), Class::Digit(_)) {
            return mant;
        }
    } else {
        return mant;
    }
    while let Class::Digit(digit) = class(byte) {
        if !push(&mut mant, digit) {
            byte = skip_digits(&mut next);
            break;
        }
        exp10 = exp10.wrapping_sub(1);
        byte = next();
    }
    exponent(byte, &mut next, negative, exp10, mant)
}

/// The first byte after a run of digits.
fn skip_digits(next: &mut impl FnMut() -> u8) -> u8 {
    loop {
        let byte = next();
        if !matches!(class(byte), Class::Digit(_)) {
            return byte;
        }
    }
}

/// The optional `E` exponent after the mantissa, then the conversion.
fn exponent(byte: u8, next: &mut impl FnMut() -> u8, negative: bool, mut exp10: i16, mant: u32) -> u32 {
    if byte == b'E' {
        let mut byte = next();
        let mut minus = false;
        if let Class::Sign = class(byte) {
            minus = byte == b'-';
            byte = next();
        }
        let Class::Digit(first) = class(byte) else { return mant };
        let mut value = first as u16;
        while let Class::Digit(digit) = class(next()) {
            value *= 10;
            if value > 2000 {
                return mant;
            }
            value += digit as u16;
        }
        exp10 = exp10.wrapping_add(if minus { (value as i16).wrapping_neg() } else { value as i16 });
    }
    decimal(negative, exp10, mant)
}

/// `fpa`: writes `±.ddddddddE±dd` and a NUL, returns the base ten exponent.
pub(crate) fn fpa(value: u32, text: &mut [u8; 15]) -> i32 {
    let mut m = value;
    if m as u8 == 0 {
        // Zero, and any positive number with biased exponent 0, print as 0.
        m = 0x41;
    }
    text[0] = if m & 0x80 != 0 { b'-' } else { b'+' };
    text[1] = b'.';
    let exp = i16::from(m as u8 & 0x7F) - 64;
    // Half a last place more, which the search below sees.
    m = m & 0xFFFF_FF00 | 0x80;
    // The power of ten at or below the number, and its decimal exponent + 1.
    // The table covers every FFP exponent, so the search stays inside it.
    let (mut index, mut exp10) = (ONE, 1i32);
    let below = |index: usize| exp < POW10[index].0 || exp == POW10[index].0 && m < POW10[index].1;
    if exp <= POW10[index].0 {
        while below(index) {
            index += 1;
            exp10 -= 1;
        }
    } else {
        while exp > POW10[index - 1].0 {
            index -= 1;
            exp10 += 1;
        }
        if !below(index - 1) {
            index -= 1;
            exp10 += 1;
        }
    }
    // |exp10| <= 19 for every FFP number; amiga.lib writes one tens digit.
    let magnitude = exp10.unsigned_abs();
    let tens = (magnitude >= 10) as u32;
    text[10..14].copy_from_slice(&[b'E', if exp10 < 0 { b'-' } else { b'+' }, b'0' + tens as u8, b'0' | (magnitude - 10 * tens) as u8]);
    // The half place stays only where that power of ten is inexact.
    if m & 0x8000_0000 == 0 || POW10[index].1 & 0xFF == 0 {
        m &= 0xFFFF_FF00;
    }
    for (place, power) in text[2..10].iter_mut().zip(&POW10[index..]) {
        let shift = (exp - power.0) as u32 & 63;
        let step = if shift >= 32 { 0 } else { power.1 >> shift };
        let mut digit = 0;
        while digit < 9 && m >= step {
            m -= step;
            digit += 1;
        }
        *place = b'0' + digit;
    }
    text[14] = 0;
    exp10
}

/// `arnd`: rounds a string from [`fpa`] (`exp` its exponent) at the digit of
/// weight 10^`place`, keeping digits of greater weight.
pub(crate) fn arnd(place: i32, exp: i32, text: &mut [u8; 14]) {
    let keep = (exp as i16).wrapping_sub(place as i16);
    if keep > 8 {
        return;
    }
    // amiga.lib rounds on the last digit it keeps, not the first it drops:
    // one digit fewer than `keep` stays.
    let at = 1 + keep.max(0) as usize;
    let mut fill = at;
    if keep <= 0 || text[at] < b'5' && keep == 1 {
        text[0] = b'+';
        text[10..14].copy_from_slice(b"E+00");
        fill = 2;
    } else if text[at] >= b'5' {
        let mut carry = at - 1;
        loop {
            if text[carry] == b'.' {
                // 9s all the way: one digit more, so the exponent grows.
                text.copy_within(2..9, 3);
                text[2] = b'1';
                fill += 1;
                if text[11] == b'+' {
                    text[13] += 1;
                    if text[13] == b':' {
                        text[13] = b'0';
                        text[12] += 1;
                    }
                } else {
                    if text[12..14] == *b"01" {
                        text[11] = b'+';
                    }
                    text[13] -= 1;
                    if text[13] == b'/' {
                        text[13] = b'9';
                        text[12] -= 1;
                    }
                }
                break;
            }
            text[carry] += 1;
            if text[carry] != b':' {
                break;
            }
            text[carry] = b'0';
            carry -= 1;
        }
    }
    for byte in text[fill..].iter_mut().take_while(|byte| **byte != b'E') {
        *byte = b'0';
    }
}
