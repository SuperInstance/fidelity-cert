//! Exact binary16 / binary32 handling.
//!
//! Every floating-point number the certificate path touches arrives as its
//! bit pattern and leaves as an exact rational: a binary16 scale, a
//! binary32 value and a rounding slack are all carried as `num / den`
//! integers, so the bound itself never evaluates a floating-point
//! expression.
//!
//! The format facts used here (sign, exponent and significand layout of
//! binary16 and binary32, the subnormal step, the unit in the last place)
//! are public specifications of those formats, re-described here in this
//! crate's own words.

use crate::error::CertError;
use crate::rational::{pow2, Rational};

/// Binary16 significand width in bits.
const F16_SIGNIFICAND_BITS: u32 = 10;
/// Binary32 significand width in bits.
const F32_SIGNIFICAND_BITS: u32 = 23;
/// Exponent bias of binary16.
const F16_BIAS: i32 = 15;
/// Exponent bias of binary32.
const F32_BIAS: i32 = 127;

/// Multiply by a power of two, exactly.
fn scale_pow2(v: &Rational, k: i32) -> Result<Rational, CertError> {
    if k >= 0 {
        v.mul_int(1i128 << k)
    } else {
        v.div_int(1i128 << (-k))
    }
}

/// The binary exponent of a positive rational: the largest `e` with
/// `2^e <= v`.
///
/// Exact for every positive rational, and never forms a product that could
/// overflow: the candidate exponent is checked with a single shift and
/// compare.
pub(crate) fn floor_log2(v: &Rational) -> i32 {
    debug_assert!(!v.is_zero());
    let n = v.num().unsigned_abs();
    let d = v.den() as u128;
    let bn = 128 - n.leading_zeros();
    let bd = 128 - d.leading_zeros();
    let candidate = bn as i32 - bd as i32;
    let at_least = if candidate >= 0 {
        // `d << candidate` is below `2^bn`, so it fits.
        (d << candidate) <= n
    } else {
        // `n << -candidate` is below `2^bd`, so it fits.
        (n << (-candidate)) >= d
    };
    if at_least {
        candidate
    } else {
        candidate - 1
    }
}

impl Rational {
    /// The exact value of a binary16 bit pattern.
    ///
    /// Infinities and NaN patterns are rejected with
    /// [`CertError::NotFinite`]; every other pattern, normal or subnormal,
    /// is a finite dyadic rational and is represented exactly.
    pub fn from_f16_bits(bits: u16) -> Result<Rational, CertError> {
        let negative = bits & 0x8000 != 0;
        let exp = ((bits >> 10) & 0x1f) as i32;
        let mant = (bits & 0x03ff) as i128;
        if exp == 0x1f {
            return Err(CertError::NotFinite);
        }
        let magnitude = if exp == 0 {
            // Subnormal: the significand is scaled by the subnormal step.
            Rational::new(mant, 1i128 << 24)?
        } else {
            let significand = (1i128 << F16_SIGNIFICAND_BITS) + mant;
            let e = exp - F16_BIAS - F16_SIGNIFICAND_BITS as i32;
            scale_pow2(&Rational::from_i128(significand), e)?
        };
        Ok(if negative { magnitude.neg() } else { magnitude })
    }

    /// The exact value of a binary32 bit pattern.
    ///
    /// Infinities and NaN patterns are rejected with
    /// [`CertError::NotFinite`]. A subnormal pattern (a magnitude below
    /// 2^-126) needs the denominator 2^149, which is outside the crate's
    /// exact number range, and is rejected with [`CertError::Overflow`]
    /// rather than approximated. Values whose magnitude leaves the `i128`
    /// range are rejected the same way.
    pub fn from_f32_bits(bits: u32) -> Result<Rational, CertError> {
        let negative = bits & 0x8000_0000 != 0;
        let exp = ((bits >> 23) & 0xff) as i32;
        let mant = (bits & 0x007f_ffff) as i128;
        if exp == 0xff {
            return Err(CertError::NotFinite);
        }
        let magnitude = if exp == 0 {
            if mant == 0 {
                // Zero is exact.
                Rational::zero()
            } else {
                // A binary32 subnormal has a denominator of 2^149, which is
                // outside the crate's exact number range.
                return Err(CertError::Overflow);
            }
        } else {
            let significand = (1i128 << F32_SIGNIFICAND_BITS) + mant;
            let e = exp - F32_BIAS - F32_SIGNIFICAND_BITS as i32;
            scale_pow2(&Rational::from_i128(significand), e)?
        };
        Ok(if negative { magnitude.neg() } else { magnitude })
    }
}

/// Round an exact rational to the nearest binary16 number, ties to even.
///
/// Returns [`CertError::F16OutOfRange`] when the value has no finite
/// binary16 neighbour.
pub(crate) fn round_to_f16(v: &Rational) -> Result<u16, CertError> {
    let negative = v.is_negative();
    let a = v.abs();
    if a.is_zero() {
        return Ok(0);
    }
    let e = floor_log2(&a);
    if e > F16_BIAS {
        return Err(CertError::F16OutOfRange);
    }
    let (exp_field, mant_field) = if e < -(F16_BIAS - 1) {
        // Subnormal range: the step is the subnormal step, 2^-24.
        let scaled = scale_pow2(&a, 24)?;
        let m = scaled.round_ties_even()?;
        if m >= (1i128 << F16_SIGNIFICAND_BITS) {
            // Rounded up into the smallest normal number.
            (1u16, 0u16)
        } else {
            (0u16, m as u16)
        }
    } else {
        let scaled = scale_pow2(&a, F16_SIGNIFICAND_BITS as i32 - e)?;
        let mut m = scaled.round_ties_even()?;
        let mut exp = e;
        if m >= (1i128 << (F16_SIGNIFICAND_BITS + 1)) {
            m = 1i128 << F16_SIGNIFICAND_BITS;
            exp += 1;
            if exp > F16_BIAS {
                return Err(CertError::F16OutOfRange);
            }
        }
        (
            (exp + F16_BIAS) as u16,
            (m - (1i128 << F16_SIGNIFICAND_BITS)) as u16,
        )
    };
    let mut bits = (exp_field << 10) | mant_field;
    if negative {
        bits |= 0x8000;
    }
    Ok(bits)
}

/// Half of the unit in the last place of binary32 at the magnitude of `v`.
///
/// This is the largest distance a correctly-rounded binary32 value can be
/// from the exact value it represents, so it is the slack a decoder's
/// arithmetic may introduce.
pub(crate) fn half_ulp_f32(v: &Rational) -> Rational {
    if v.is_zero() {
        return Rational::zero();
    }
    let e = floor_log2(&v.abs());
    if e < -(F32_BIAS - 1) {
        // Subnormal range: the step is fixed at 2^-149.
        pow2(-149 - 1)
    } else {
        pow2(e - (F32_SIGNIFICAND_BITS as i32 + 1))
    }
}

/// Half of the unit in the last place of binary16 at the magnitude of `v`.
pub(crate) fn half_ulp_f16(v: &Rational) -> Rational {
    if v.is_zero() {
        return Rational::zero();
    }
    let e = floor_log2(&v.abs());
    if e < -(F16_BIAS - 1) {
        pow2(-(F16_BIAS - 1) - 10)
    } else {
        pow2(e - (F16_SIGNIFICAND_BITS as i32 + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary16_patterns_are_exact() {
        // 1.0 is exponent 15, no significand bits.
        assert_eq!(Rational::from_f16_bits(0x3c00).unwrap(), Rational::one());
        // -2.0 is exponent 16, no significand bits.
        assert_eq!(
            Rational::from_f16_bits(0xc000).unwrap(),
            Rational::from_i128(-2)
        );
        // 0.5 is exponent 14, no significand bits.
        assert_eq!(
            Rational::from_f16_bits(0x3800).unwrap(),
            Rational::new(1, 2).unwrap()
        );
        // The largest finite binary16 number is 65504.
        assert_eq!(
            Rational::from_f16_bits(0x7bff).unwrap(),
            Rational::from_i128(65504)
        );
        // The smallest positive subnormal is 2^-24.
        assert_eq!(
            Rational::from_f16_bits(0x0001).unwrap(),
            Rational::new(1, 1 << 24).unwrap()
        );
        // Infinities and NaN are rejected.
        assert_eq!(Rational::from_f16_bits(0x7c00), Err(CertError::NotFinite));
        assert_eq!(Rational::from_f16_bits(0x7e00), Err(CertError::NotFinite));
    }

    #[test]
    fn binary32_patterns_are_exact() {
        assert_eq!(
            Rational::from_f32_bits(0x3f80_0000).unwrap(),
            Rational::one()
        );
        assert_eq!(
            Rational::from_f32_bits(0xbf80_0000).unwrap(),
            Rational::from_i128(-1)
        );
        // A binary32 subnormal needs the denominator 2^149, which is
        // outside the crate's exact number range.
        assert_eq!(
            Rational::from_f32_bits(0x0000_0001),
            Err(CertError::Overflow)
        );
        assert_eq!(
            Rational::from_f32_bits(0x3f00_0000).unwrap(),
            Rational::new(1, 2).unwrap()
        );
    }

    #[test]
    fn rounding_to_binary16_is_nearest_and_ties_to_even() {
        // 1.0 stays 1.0.
        assert_eq!(round_to_f16(&Rational::one()).unwrap(), 0x3c00);
        // Just above the midpoint between 1.0 and the next binary16 value.
        let mid = Rational::one()
            .add(&Rational::new(1, 2048).unwrap())
            .unwrap();
        // The tie goes to the even significand: 1.0 has significand 1024.
        assert_eq!(round_to_f16(&mid).unwrap(), 0x3c00);
        // Just below the midpoint rounds down.
        let below = Rational::one()
            .add(&Rational::new(1, 4096).unwrap())
            .unwrap();
        assert_eq!(round_to_f16(&below).unwrap(), 0x3c00);
        // 65504 is exactly representable.
        assert_eq!(round_to_f16(&Rational::from_i128(65504)).unwrap(), 0x7bff);
        // Values beyond the binary16 range are rejected.
        assert_eq!(
            round_to_f16(&Rational::from_i128(100_000)),
            Err(CertError::F16OutOfRange)
        );
        // Subnormals round to the subnormal grid.
        assert_eq!(
            round_to_f16(&Rational::new(1, 1 << 25).unwrap()).unwrap(),
            0x0000
        );
        assert_eq!(
            round_to_f16(&Rational::new(3, 1 << 25).unwrap()).unwrap(),
            0x0002
        );
    }

    #[test]
    fn binary_exponents_are_exact() {
        assert_eq!(floor_log2(&Rational::one()), 0);
        assert_eq!(floor_log2(&Rational::new(1, 2).unwrap()), -1);
        assert_eq!(floor_log2(&Rational::new(3, 2).unwrap()), 0);
        assert_eq!(floor_log2(&Rational::new(1, 3).unwrap()), -2);
        assert_eq!(floor_log2(&Rational::from_i128(8)), 3);
        assert_eq!(floor_log2(&Rational::from_i128(7)), 2);
    }

    #[test]
    fn half_ulp_follows_the_format() {
        // binary32: at 1.0 the step is 2^-23, so half a step is 2^-24.
        assert_eq!(
            half_ulp_f32(&Rational::one()),
            Rational::new(1, 1 << 24).unwrap()
        );
        // binary16: at 1.0 the step is 2^-10, so half a step is 2^-11.
        assert_eq!(
            half_ulp_f16(&Rational::one()),
            Rational::new(1, 1 << 11).unwrap()
        );
        // Zero is exact.
        assert!(half_ulp_f32(&Rational::zero()).is_zero());
    }
}
