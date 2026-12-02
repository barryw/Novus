use super::expf128::expf128;

// NIST DLMF 7.9.1: the continued fraction evaluates erfc without subtracting
// a value close to one. The positive series avoids cancellation for small x.
fn erf_series(x: f128) -> f128 {
    let square = x * x;
    let mut term = x;
    let mut sum = x;
    for n in 0..256 {
        term *= 2.0 * square / ((2 * n + 3) as f128);
        let next = sum + term;
        if next == sum {
            break;
        }
        sum = next;
    }
    core::f128::consts::FRAC_2_SQRT_PI * expf128(-square) * sum
}

fn erfc_fraction(x: f128) -> f128 {
    if x >= 107.0 {
        return 0.0;
    }
    let square = x * x;
    let count = ((1200.0 / square) as u32)
        .max(if x < 8.0 { 60 } else { 30 })
        .min(800);
    let mut denominator = x;
    for n in (1..=count).rev() {
        denominator = x + (n as f128 * 0.5) / denominator;
    }
    let low_square = x.mul_add(x, -square);
    let scale = core::f128::consts::FRAC_1_SQRT_PI / denominator;
    expf128(-square) * expf128(-low_square) * scale
}

pub fn erff128(x: f128) -> f128 {
    if x.is_nan() {
        return x + x;
    }
    if x.is_infinite() {
        return 1.0f128.copysign(x);
    }
    let magnitude = x.abs();
    let value = if magnitude < 1.25 {
        erf_series(magnitude)
    } else {
        1.0 - erfc_fraction(magnitude)
    };
    value.copysign(x)
}

pub fn erfcf128(x: f128) -> f128 {
    if x.is_nan() {
        return x + x;
    }
    if x == f128::INFINITY {
        return 0.0;
    }
    if x == f128::NEG_INFINITY {
        return 2.0;
    }
    let magnitude = x.abs();
    let value = if magnitude < 1.25 {
        1.0 - erf_series(magnitude)
    } else {
        erfc_fraction(magnitude)
    };
    if x.is_sign_negative() {
        2.0 - value
    } else {
        value
    }
}
