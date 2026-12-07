use super::{cbrt::cbrt, frexp::frexpf128, ldexp::ldexpf128, sqrt::sqrtf128};

pub fn cbrtf128(x: f128) -> f128 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let a = x.abs();
    let (mantissa, exponent) = frexpf128(a);
    let scale = exponent.div_euclid(3);
    let remainder = exponent.rem_euclid(3);
    let mut y = ldexpf128(cbrt(ldexpf128(mantissa, remainder) as f64) as f128, scale);
    y += (a / (y * y) - y) / 3.0;
    y += (a / (y * y) - y) / 3.0;
    if x < 0.0 { -y } else { y }
}

pub fn hypotf128(x: f128, y: f128) -> f128 {
    let mut a = x.abs();
    let mut b = y.abs();
    if a.is_infinite() || b.is_infinite() {
        return f128::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return a + b;
    }
    if a < b {
        // Not `mem::swap`: in an unoptimized build it instantiates core code
        // that compiler-builtins is not allowed to call.
        let larger = b;
        b = a;
        a = larger;
    }
    if b == 0.0 {
        return a;
    }
    let ratio = b / a;
    a * sqrtf128(1.0 + ratio * ratio)
}
