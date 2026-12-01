use super::frexp::frexpf128;

fn log_from_t(t: f128) -> f128 {
    let square = t * t;
    // atanh series on |t| <= 3 - 2*sqrt(2), with tail below binary128 precision.
    const COEFFICIENTS: [f128; 29] = [
        f128::from_bits(0x3ff915b1e5f75270d0456c797dd49c34),
        f128::from_bits(0x3ff91f7047dc11f7047dc11f7047dc12),
        f128::from_bits(0x3ff929e4129e4129e4129e4129e4129e),
        f128::from_bits(0x3ff93521cfb2b78c13521cfb2b78c135),
        f128::from_bits(0x3ff94141414141414141414141414141),
        f128::from_bits(0x3ff94e5e0a72f05397829cbc14e5e0a7),
        f128::from_bits(0x3ff95c9882b9310572620ae4c415c988),
        f128::from_bits(0x3ff96c16c16c16c16c16c16c16c16c17),
        f128::from_bits(0x3ff97d05f417d05f417d05f417d05f41),
        f128::from_bits(0x3ff98f9c18f9c18f9c18f9c18f9c18fa),
        f128::from_bits(0x3ff9a41a41a41a41a41a41a41a41a41a),
        f128::from_bits(0x3ff9bacf914c1bacf914c1bacf914c1c),
        f128::from_bits(0x3ff9d41d41d41d41d41d41d41d41d41d),
        f128::from_bits(0x3ff9f07c1f07c1f07c1f07c1f07c1f08),
        f128::from_bits(0x3ffa0842108421084210842108421084),
        f128::from_bits(0x3ffa1a7b9611a7b9611a7b9611a7b961),
        f128::from_bits(0x3ffa2f684bda12f684bda12f684bda13),
        f128::from_bits(0x3ffa47ae147ae147ae147ae147ae147b),
        f128::from_bits(0x3ffa642c8590b21642c8590b21642c86),
        f128::from_bits(0x3ffa8618618618618618618618618618),
        f128::from_bits(0x3ffaaf286bca1af286bca1af286bca1b),
        f128::from_bits(0x3ffae1e1e1e1e1e1e1e1e1e1e1e1e1e2),
        f128::from_bits(0x3ffb1111111111111111111111111111),
        f128::from_bits(0x3ffb3b13b13b13b13b13b13b13b13b14),
        f128::from_bits(0x3ffb745d1745d1745d1745d1745d1746),
        f128::from_bits(0x3ffbc71c71c71c71c71c71c71c71c71c),
        f128::from_bits(0x3ffc2492492492492492492492492492),
        f128::from_bits(0x3ffc999999999999999999999999999a),
        f128::from_bits(0x3ffd5555555555555555555555555555),
    ];
    let mut polynomial = COEFFICIENTS[0];
    for coefficient in &COEFFICIENTS[1..] {
        polynomial = *coefficient + square * polynomial;
    }
    2.0f128 * t * (1.0f128 + square * polynomial)
}

fn reduced_log(x: f128) -> (f128, i32) {
    let (mut mantissa, mut exponent) = frexpf128(x);
    if mantissa < core::f128::consts::FRAC_1_SQRT_2 {
        mantissa *= 2.0;
        exponent -= 1;
    }
    let t = (mantissa - 1.0) / (mantissa + 1.0);
    (log_from_t(t), exponent)
}

pub fn logf128(x: f128) -> f128 {
    if x.is_nan() {
        return x + x;
    }
    if x == 0.0 {
        return f128::NEG_INFINITY;
    }
    if x < 0.0 {
        return f128::NAN;
    }
    if x.is_infinite() {
        return x;
    }
    let (fraction, exponent) = reduced_log(x);
    fraction + (exponent as f128) * core::f128::consts::LN_2
}

pub fn log1pf128(x: f128) -> f128 {
    if x == 0.0 {
        return x;
    }
    if x.abs() < 0.25f128 {
        return log_from_t(x / (2.0f128 + x));
    }
    logf128(1.0f128 + x)
}

pub fn log2f128(x: f128) -> f128 {
    if x <= 0.0 || !x.is_finite() {
        return logf128(x);
    }
    let (fraction, exponent) = reduced_log(x);
    (exponent as f128) + fraction * core::f128::consts::LOG2_E
}

pub fn log10f128(x: f128) -> f128 {
    if x <= 0.0 || !x.is_finite() {
        return logf128(x);
    }
    let (fraction, exponent) = reduced_log(x);
    fraction * core::f128::consts::LOG10_E
        + (exponent as f128) * core::f128::consts::LOG10_2
}
