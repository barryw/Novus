//! Fixed-point numbers for positions and speeds, with no floating point.
//!
//! The 68020 has no FPU, so `f32` arithmetic runs in software. [`Fixed`] is a
//! 32-bit number with 16 fraction bits (±32,767 in steps of 1/65,536) that
//! fits one register: adding is one `add.l`, multiplying one `muls.l`.
//!
//! Write constants with [`Fixed::lit`], which parses at compile time:
//! `Fixed::lit("1.5")`. `Fixed::from_num(1.5)` converts a float at run time
//! and pulls in software floating point.
//!
//! The whole [`fixed`] crate is re-exported for other widths.
//!
//! Time per call on the Miggy1200 (68020, `toolchain/bench/sdkbench`), loop
//! included:
//!
//! | | 14 MHz, chip RAM only | 28 MHz, fast RAM |
//! |---|---|---|
//! | [`sin`] | 18 µs | 7.8 µs |
//! | [`atan2`] | 37 µs | 18 µs |
//! | `Fixed::sqrt` | 46 µs | 21 µs |
//! | `Fixed` divide | 32 µs | 15 µs |
//! | `i32` divide | 4.9 µs | 2.4 µs |
//! | `f32` sine and square root, software | 2,006 µs | 1,120 µs |

pub use fixed;

/// The SDK's number for positions and speeds: 16 integer and 16 fraction bits.
pub type Fixed = fixed::types::I16F16;

/// A value usable where the SDK takes a [`Fixed`]: `Fixed` itself, or an
/// integer, so `100` works as well as `Fixed::lit("100")`.
///
/// Integers outside ±32,767 clamp to [`Fixed::MAX`] or [`Fixed::MIN`].
/// Floats are deliberately not accepted, so software floating point cannot
/// slip in unnoticed:
///
/// ```compile_fail,E0599
/// use amiga::math::IntoFixed;
/// let _ = 1.5f32.into_fixed();
/// ```
pub trait IntoFixed {
    /// The value as a [`Fixed`].
    fn into_fixed(self) -> Fixed;
}

impl IntoFixed for Fixed {
    fn into_fixed(self) -> Fixed {
        self
    }
}

macro_rules! exact {
    ($($t:ty),*) => {$(
        impl IntoFixed for $t {
            fn into_fixed(self) -> Fixed {
                Fixed::from_bits(i32::from(self) << 16)
            }
        }
    )*};
}
exact!(i8, u8, i16);

macro_rules! clamped {
    ($($t:ty),*) => {$(
        impl IntoFixed for $t {
            fn into_fixed(self) -> Fixed {
                Fixed::saturating_from_num(self)
            }
        }
    )*};
}
clamped!(u16, i32, u32, i64, u64, usize, isize);

mod tables;

/// A direction as a binary angle: 65,536 units make one full turn.
///
/// Adding and subtracting wrap around the circle for free, and the top bits
/// index [`sin`]'s table directly. 90 degrees is [`Angle::QUARTER`] (16,384).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Angle(pub u16);

impl Angle {
    /// No turn.
    pub const ZERO: Angle = Angle(0);
    /// 90 degrees.
    pub const QUARTER: Angle = Angle(16_384);
    /// 180 degrees.
    pub const HALF: Angle = Angle(32_768);
    /// 270 degrees.
    pub const THREE_QUARTERS: Angle = Angle(49_152);

    /// Whole degrees, any sign or size, rounded to the nearest unit.
    pub fn degrees(degrees: i32) -> Angle {
        let degrees = degrees.rem_euclid(360) as u32;
        Angle(((degrees * 65_536 + 180) / 360) as u16)
    }

    /// Radians, any sign or size, within 0.72 units: half a unit of
    /// rounding, and the 16.16 approximation of 65,536 / 2π.
    pub fn radians(radians: Fixed) -> Angle {
        // 65,536 / 2π in 16.16 fixed point; the product of two 32-bit
        // values, plus a half for rounding, never overflows 64 bits.
        const UNITS_PER_RADIAN: i64 = 683_565_276;
        Angle(((i64::from(radians.to_bits()) * UNITS_PER_RADIAN + (1 << 31)) >> 32) as u16)
    }
}

impl core::ops::Add for Angle {
    type Output = Angle;
    fn add(self, other: Angle) -> Angle {
        Angle(self.0.wrapping_add(other.0))
    }
}

impl core::ops::Sub for Angle {
    type Output = Angle;
    fn sub(self, other: Angle) -> Angle {
        Angle(self.0.wrapping_sub(other.0))
    }
}

impl core::ops::Neg for Angle {
    type Output = Angle;
    fn neg(self) -> Angle {
        Angle(self.0.wrapping_neg())
    }
}

impl core::ops::AddAssign for Angle {
    fn add_assign(&mut self, other: Angle) {
        *self = *self + other;
    }
}

impl core::ops::SubAssign for Angle {
    fn sub_assign(&mut self, other: Angle) {
        *self = *self - other;
    }
}

/// Sine from a table, within 2/65,536 of the true value.
pub fn sin(angle: Angle) -> Fixed {
    let position = i32::from(angle.0 & 0x3FFF);
    Fixed::from_bits(match angle.0 >> 14 {
        0 => quarter_sine(position),
        1 => quarter_sine(0x4000 - position),
        2 => -quarter_sine(position),
        _ => -quarter_sine(0x4000 - position),
    })
}

/// Cosine from a table, within 2/65,536 of the true value.
pub fn cos(angle: Angle) -> Fixed {
    sin(angle + Angle::QUARTER)
}

/// Sine and cosine together.
pub fn sin_cos(angle: Angle) -> (Fixed, Fixed) {
    (sin(angle), cos(angle))
}

/// Sine of `position` units (`0..=0x4000`) into the first quarter turn, in
/// 16.16 bits, interpolated between the table's entries 64 units apart.
fn quarter_sine(position: i32) -> i32 {
    let (index, fraction) = ((position >> 6) as usize, position & 63);
    let low = tables::SINE[index];
    if fraction == 0 {
        // At 0x4000 the index is 256, the last entry: never read past it.
        return low;
    }
    low + (((tables::SINE[index + 1] - low) * fraction + 32) >> 6)
}

/// The direction of the point (`x`, `y`) from the origin, within 2 units of
/// the true angle. `atan2(0, 0)` is [`Angle::ZERO`].
pub fn atan2(y: Fixed, x: Fixed) -> Angle {
    let (ax, ay) = (x.to_bits().unsigned_abs(), y.to_bits().unsigned_abs());
    if ax == 0 && ay == 0 {
        return Angle::ZERO;
    }
    // The ratio of the smaller to the larger, 0 to 1, read from the table.
    let (mut small, mut large) = if ay <= ax { (ay, ax) } else { (ax, ay) };
    // Shift both until `small << 16` fits 32 bits, so the divide stays
    // 32-bit (`divu.l`) and never calls the 64-bit helper.
    let shift = 16u32.saturating_sub(large.leading_zeros());
    small >>= shift;
    large >>= shift;
    let ratio = ((small << 16) + large / 2) / large; // 0..=65536, rounded
    let (index, fraction) = ((ratio >> 8) as usize, ratio & 255);
    let low = u32::from(tables::ATAN[index]);
    let mut turn = if fraction == 0 {
        // A ratio of exactly 1 is index 256, the last entry.
        low
    } else {
        low + (((u32::from(tables::ATAN[index + 1]) - low) * fraction + 128) >> 8)
    } as u16;
    // Up to here the angle is within the first octant; fold it out.
    if ay > ax {
        turn = 16_384 - turn;
    }
    Angle(match (x.is_negative(), y.is_negative()) {
        (false, false) => turn,
        (true, false) => 32_768 - turn,
        (true, true) => 32_768 + turn,
        (false, true) => turn.wrapping_neg(),
    })
}
