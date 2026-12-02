use super::{
    expf128::{expf128, expm1f128},
    logf128::{log1pf128, logf128},
    sqrt::sqrtf128,
};

const LN2: f128 = 0.693147180559945309417232121458176568_f128;
const HALF_E: f128 = 0.5 * core::f128::consts::E;
const TINY: f128 = f128::from_bits(((0x3fff - 56) as u128) << 112);
const LARGE: f128 = f128::from_bits(((0x3fff + 56) as u128) << 112);

pub fn sinhf128(x: f128) -> f128 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let a = x.abs();
    let y = if a < TINY {
        a
    } else if a < 1.0 {
        let t = expm1f128(a);
        0.5 * (t + t / (1.0 + t))
    } else if a < 60.0 {
        let t = expf128(a);
        0.5 * (t - 1.0 / t)
    } else if a < 11356.0 {
        0.5 * expf128(a)
    } else {
        expf128(a - 1.0) * HALF_E
    };
    if x < 0.0 { -y } else { y }
}

pub fn coshf128(x: f128) -> f128 {
    let a = x.abs();
    if !a.is_finite() {
        return a;
    }
    if a < TINY {
        return 1.0;
    }
    if a < 1.0 {
        let t = expm1f128(a);
        return 1.0 + t * t / (2.0 * (1.0 + t));
    }
    if a < 60.0 {
        let t = expf128(a);
        return 0.5 * (t + 1.0 / t);
    }
    if a < 11356.0 {
        return 0.5 * expf128(a);
    }
    expf128(a - 1.0) * HALF_E
}

pub fn tanhf128(x: f128) -> f128 {
    if x == 0.0 || x.is_nan() {
        return x;
    }
    let a = x.abs();
    let y = if a < TINY {
        a
    } else if a >= 60.0 {
        1.0
    } else {
        let t = expm1f128(-2.0 * a);
        -t / (2.0 + t)
    };
    if x < 0.0 { -y } else { y }
}

pub fn asinhf128(x: f128) -> f128 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let a = x.abs();
    let y = if a < TINY {
        a
    } else if a < 2.0 {
        log1pf128(a + a * a / (sqrtf128(1.0 + a * a) + 1.0))
    } else if a < LARGE {
        logf128(2.0 * a + 1.0 / (sqrtf128(a * a + 1.0) + a))
    } else {
        logf128(a) + LN2
    };
    if x < 0.0 { -y } else { y }
}

pub fn acoshf128(x: f128) -> f128 {
    if x < 1.0 {
        return f128::NAN;
    }
    if x == 1.0 {
        return 0.0;
    }
    if !x.is_finite() {
        return x;
    }
    if x < 2.0 {
        let t = x - 1.0;
        return log1pf128(t + sqrtf128(t * t + 2.0 * t));
    }
    if x < LARGE {
        return logf128(2.0 * x - 1.0 / (x + sqrtf128(x * x - 1.0)));
    }
    logf128(x) + LN2
}
