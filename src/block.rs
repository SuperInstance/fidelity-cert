//! Encoding, parsing and reconstruction of quantized blocks.
//!
//! The certificate is built from the *stored bytes*, not from the encoder's
//! intentions: a block is parsed back into its scale, its minimum and its
//! codes, and the error bounds are computed against those. A certificate
//! therefore describes the block that is on disk, whoever produced it.
//!
//! # The encoder's rules (this crate's design)
//!
//! - The block scale is derived from the block's own extreme values, then
//!   rounded to binary16. For the symmetric kinds the scale is the largest
//!   magnitude divided by the number of representable steps below zero
//!   (`8`, `16` and `127` for `Q4_0`, `Q5_0` and `Q8_0`); for the
//!   asymmetric kinds it is the span of the block divided by the number of
//!   codes (`15` and `31`).
//! - The minimum of an asymmetric kind is the block's smallest value,
//!   rounded to binary16.
//! - A value is mapped onto a code by dividing it by the *stored* scale and
//!   rounding to the nearest integer, ties to even, then clamping to the
//!   code range. The division is exact: it is evaluated in rational
//!   arithmetic, never in floating point.
//!
//! Ties to even is a choice of this crate, not a promise about any other
//! implementation. It makes the encoder reproducible and its output
//! independent of the host's rounding mode; an implementation that breaks
//! ties differently produces different bytes, and the certificate for those
//! bytes is still exact.

use core::cmp::Ordering;

use interval_core::Interval;

use crate::bound::Bound;
use crate::cert::ElementBound;
use crate::error::CertError;
use crate::float::{floor_log2, half_ulp_f16, half_ulp_f32, round_to_f16};
use crate::format::{DestFormat, QuantKind, BLOCK_VALUES};
use crate::rational::Rational;

/// Resolution of the certified bounds, in bits below the block scale.
///
/// A block's bounds are expressed in a unit that is `2^-32` of the block
/// scale, so the resolution follows the data instead of an absolute scale.
const UNIT_BITS: i32 = 32;

/// The stored parameters of one quantized block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockParams {
    /// The block scale, as its binary16 bit pattern.
    pub scale_bits: u16,
    /// The block minimum, as its binary16 bit pattern; zero for the kinds
    /// that store no minimum.
    pub min_bits: u16,
    /// The 32 codes of the block.
    pub codes: [i32; BLOCK_VALUES],
}

impl BlockParams {
    /// The block scale as an exact rational.
    pub fn scale(&self) -> Result<Rational, CertError> {
        Rational::from_f16_bits(self.scale_bits)
    }

    /// The block minimum as an exact rational.
    pub fn min(&self) -> Result<Rational, CertError> {
        Rational::from_f16_bits(self.min_bits)
    }
}

/// A block's bytes, in a fixed-size buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockBytes {
    buf: [u8; 34],
    len: u8,
}

impl BlockBytes {
    /// The block's bytes.
    pub fn as_slice(&self) -> &[u8] {
        &self.buf[..self.len as usize]
    }

    /// The block's length in bytes.
    pub fn len(&self) -> usize {
        self.len as usize
    }

    /// True when the block carries no bytes.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Derive the block parameters for a block of values.
///
/// See the module documentation for the rules this applies.
pub fn encode_params(kind: QuantKind, values: &[Rational]) -> Result<BlockParams, CertError> {
    if values.len() != BLOCK_VALUES {
        return Err(CertError::BadValueCount {
            expected: BLOCK_VALUES,
            got: values.len(),
        });
    }
    let mut codes = [0i32; BLOCK_VALUES];
    match kind {
        QuantKind::Q4_0 | QuantKind::Q5_0 | QuantKind::Q8_0 => {
            let mut amax = Rational::zero();
            for value in values {
                let magnitude = value.abs();
                if magnitude.cmp_rational(&amax) == Ordering::Greater {
                    amax = magnitude;
                }
            }
            let steps = match kind {
                QuantKind::Q4_0 => 8i128,
                QuantKind::Q5_0 => 16i128,
                _ => 127i128,
            };
            let nominal = amax.div_int(steps)?;
            let scale_bits = round_to_f16(&nominal)?;
            let scale = Rational::from_f16_bits(scale_bits)?;
            for (slot, value) in codes.iter_mut().zip(values.iter()) {
                *slot = code_for(kind, value, &scale, kind.offset(), None)?;
            }
            Ok(BlockParams {
                scale_bits,
                min_bits: 0,
                codes,
            })
        }
        QuantKind::Q4_1 | QuantKind::Q5_1 => {
            let mut largest = values[0];
            let mut smallest = values[0];
            for value in values.iter().skip(1) {
                if value.cmp_rational(&largest) == Ordering::Greater {
                    largest = *value;
                }
                if value.cmp_rational(&smallest) == Ordering::Less {
                    smallest = *value;
                }
            }
            let span = largest.sub(&smallest)?;
            let nominal = span.div_int(kind.code_max() as i128)?;
            let min_bits = round_to_f16(&smallest)?;
            let minimum = Rational::from_f16_bits(min_bits)?;
            let scale_bits = round_to_f16(&nominal)?;
            let scale = Rational::from_f16_bits(scale_bits)?;
            for (slot, value) in codes.iter_mut().zip(values.iter()) {
                *slot = code_for(kind, value, &scale, 0, Some(&minimum))?;
            }
            Ok(BlockParams {
                scale_bits,
                min_bits,
                codes,
            })
        }
    }
}

/// Map one value onto its code.
///
/// The ratio is evaluated exactly; ties go to even; the result is clamped
/// to the kind's code range.
fn code_for(
    kind: QuantKind,
    value: &Rational,
    scale: &Rational,
    offset: i32,
    minimum: Option<&Rational>,
) -> Result<i32, CertError> {
    if scale.is_zero() {
        // A zero scale stores only the offset (or only the minimum).
        return Ok(match minimum {
            Some(_) => 0,
            None => offset,
        });
    }
    let shifted = match minimum {
        Some(m) => value.sub(m)?,
        None => *value,
    };
    // `scale` is dyadic with an odd numerator: scale = ms * 2^es.
    let ms = scale.num();
    let es = if scale.den() == 1 {
        0i32
    } else {
        -(scale.den().trailing_zeros() as i32)
    };
    let num = if es < 0 {
        shifted
            .num()
            .checked_shl((-es) as u32)
            .ok_or(CertError::Overflow)?
    } else {
        shifted.num()
    };
    let den = shifted
        .den()
        .checked_mul(ms)
        .ok_or(CertError::Overflow)?
        .checked_shl(es.max(0) as u32)
        .ok_or(CertError::Overflow)?;
    let rounded = round_ratio_ties_even(num, den)?;
    let code = rounded
        .checked_add(offset as i128)
        .ok_or(CertError::Overflow)?;
    let clamped = code.clamp(kind.code_min() as i128, kind.code_max() as i128);
    Ok(clamped as i32)
}

/// Round the exact ratio `num / den` to the nearest integer, ties to even.
fn round_ratio_ties_even(num: i128, den: i128) -> Result<i128, CertError> {
    if den <= 0 {
        return Err(CertError::DivByZero);
    }
    let floor = num.div_euclid(den);
    let rem = num.rem_euclid(den);
    if rem == 0 {
        return Ok(floor);
    }
    let twice = (rem as u128) * 2;
    let den_u = den as u128;
    if twice > den_u {
        return floor.checked_add(1).ok_or(CertError::Overflow);
    }
    if twice == den_u && floor % 2 != 0 {
        // Exactly half way: the tie goes to the even neighbour.
        return floor.checked_add(1).ok_or(CertError::Overflow);
    }
    Ok(floor)
}

/// Serialise block parameters into their stored byte layout.
pub fn serialize(kind: QuantKind, params: &BlockParams) -> BlockBytes {
    let mut buf = [0u8; 34];
    buf[0..2].copy_from_slice(&params.scale_bits.to_le_bytes());
    let mut offset = 2usize;
    if kind.has_min() {
        buf[2..4].copy_from_slice(&params.min_bits.to_le_bytes());
        offset = 4;
    }
    match kind {
        QuantKind::Q4_0 | QuantKind::Q4_1 => {
            for pair in 0..16 {
                buf[offset + pair] = (params.codes[2 * pair] & 0x0f) as u8
                    | ((params.codes[2 * pair + 1] & 0x0f) as u8) << 4;
            }
        }
        QuantKind::Q5_0 | QuantKind::Q5_1 => {
            let mut high_bits: u32 = 0;
            for (index, code) in params.codes.iter().enumerate() {
                if code & 0x10 != 0 {
                    high_bits |= 1 << index;
                }
            }
            buf[offset..offset + 4].copy_from_slice(&high_bits.to_le_bytes());
            offset += 4;
            for pair in 0..16 {
                buf[offset + pair] = (params.codes[2 * pair] & 0x0f) as u8
                    | ((params.codes[2 * pair + 1] & 0x0f) as u8) << 4;
            }
        }
        QuantKind::Q8_0 => {
            for (index, code) in params.codes.iter().enumerate() {
                buf[2 + index] = *code as i8 as u8;
            }
        }
    }
    BlockBytes {
        buf,
        len: kind.block_len() as u8,
    }
}

/// Parse a block back into its stored parameters.
pub fn parse(kind: QuantKind, bytes: &[u8]) -> Result<BlockParams, CertError> {
    if bytes.len() != kind.block_len() {
        return Err(CertError::BadBlockLength {
            expected: kind.block_len(),
            got: bytes.len(),
        });
    }
    let scale_bits = u16::from_le_bytes([bytes[0], bytes[1]]);
    let mut codes = [0i32; BLOCK_VALUES];
    let min_bits = if kind.has_min() {
        u16::from_le_bytes([bytes[2], bytes[3]])
    } else {
        0
    };
    match kind {
        QuantKind::Q4_0 | QuantKind::Q4_1 => {
            let offset = if kind.has_min() { 4 } else { 2 };
            for pair in 0..16 {
                let byte = bytes[offset + pair];
                codes[2 * pair] = (byte & 0x0f) as i32;
                codes[2 * pair + 1] = (byte >> 4) as i32;
            }
        }
        QuantKind::Q5_0 | QuantKind::Q5_1 => {
            let offset = if kind.has_min() { 4 } else { 2 };
            let high_bits = u32::from_le_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ]);
            let nibble_offset = offset + 4;
            for pair in 0..16 {
                let byte = bytes[nibble_offset + pair];
                codes[2 * pair] =
                    (byte & 0x0f) as i32 | (((high_bits >> (2 * pair)) & 1) as i32) << 4;
                codes[2 * pair + 1] =
                    (byte >> 4) as i32 | (((high_bits >> (2 * pair + 1)) & 1) as i32) << 4;
            }
        }
        QuantKind::Q8_0 => {
            for index in 0..BLOCK_VALUES {
                codes[index] = bytes[2 + index] as i8 as i32;
            }
        }
    }
    Ok(BlockParams {
        scale_bits,
        min_bits,
        codes,
    })
}

/// The two quantities a decoder computes for one code.
///
/// `product` is the code multiplied by the stored scale; `sum` is the value
/// the decoder ends up with, which for the symmetric kinds is the product
/// itself.
fn reconstruction_parts(
    kind: QuantKind,
    scale: &Rational,
    minimum: &Rational,
    code: i32,
) -> Result<(Rational, Rational), CertError> {
    if kind.is_asymmetric() {
        let product = scale.mul_int(code as i128)?;
        let sum = product.add(minimum)?;
        Ok((product, sum))
    } else {
        let adjusted = code as i128 - kind.offset() as i128;
        let product = scale.mul_int(adjusted)?;
        Ok((product, product))
    }
}

/// The slack a decoder's arithmetic may add to the reconstruction.
///
/// The decoder multiplies the stored scale by a small integer and, for the
/// asymmetric kinds, adds the stored minimum. Each of those steps may round
/// by at most half a unit in the last place of the format the values are
/// materialised in, so the reconstruction is known to within the sum of
/// those halves.
fn decoder_slack(
    kind: QuantKind,
    dest: DestFormat,
    product: &Rational,
    sum: &Rational,
) -> Result<Rational, CertError> {
    let mut slack = half_ulp_f32(product);
    if kind.is_asymmetric() {
        slack = slack.add(&half_ulp_f32(sum))?;
    }
    if dest == DestFormat::F16 {
        // A binary16 destination rounds once more. Two binary16 steps are
        // allowed for, so the final rounding is covered with a factor of
        // two of headroom.
        slack = slack.add(&half_ulp_f16(sum).mul_int(2)?)?;
    }
    Ok(slack)
}

/// Convert an exact value into the block's scaled integer domain.
///
/// The scaled value is `v * 2^shift`, returned as the outward integer
/// interval that contains it.
fn scaled_iv(v: &Rational, shift: i32) -> Result<Interval, CertError> {
    let (num, den) = if shift >= 0 {
        // Cancel the power of two the shift would otherwise multiply past
        // the top of the integer range.
        let cancel = (v.den().trailing_zeros() as i32).min(shift);
        let num = v
            .num()
            .checked_shl((shift - cancel) as u32)
            .ok_or(CertError::Overflow)?;
        (num, v.den() >> cancel)
    } else {
        let den = v
            .den()
            .checked_shl((-shift) as u32)
            .ok_or(CertError::Overflow)?;
        (v.num(), den)
    };
    let numerator = Interval::new(num, num)?;
    let divisor = Interval::new(den, den)?;
    Ok(numerator.div(divisor)?)
}

/// Compute the certified error bound of every element of a block.
///
/// Returns the per-element bounds and the largest of them.
pub(crate) fn element_bounds(
    kind: QuantKind,
    params: &BlockParams,
    values: &[Rational],
    dest: DestFormat,
) -> Result<([ElementBound; BLOCK_VALUES], Bound), CertError> {
    if values.len() != BLOCK_VALUES {
        return Err(CertError::BadValueCount {
            expected: BLOCK_VALUES,
            got: values.len(),
        });
    }
    let scale = params.scale()?;
    let minimum = params.min()?;
    let magnitude = scale.abs();
    let exponent = if magnitude.is_zero() {
        0
    } else {
        floor_log2(&magnitude)
    };
    // The unit the bounds are expressed in: 2^-32 of the block scale.
    let unit_exp = exponent - UNIT_BITS;
    let shift = -unit_exp;

    let mut bounds = [ElementBound::zero(); BLOCK_VALUES];
    let mut largest = Bound::zero();
    for index in 0..BLOCK_VALUES {
        let (product, sum) = reconstruction_parts(kind, &scale, &minimum, params.codes[index])?;
        let slack = decoder_slack(kind, dest, &product, &sum)?;

        let values_iv = scaled_iv(&values[index], shift)?;
        let exact_iv = scaled_iv(&sum, shift)?;
        let slack_iv = scaled_iv(&slack, shift)?;

        let difference = values_iv.sub(exact_iv)?;
        let magnitude_iv = difference.hull(difference.neg()?);
        let low_side = magnitude_iv.low;
        let high_side = magnitude_iv.high;
        let slack_high = slack_iv.high;

        let low_point = Interval::new(low_side, low_side)?;
        let slack_point = Interval::new(slack_high, slack_high)?;
        let non_negative = Interval::new(0, i128::MAX)?;
        let lower = low_point.sub(slack_point)?.intersect(non_negative).low;
        let upper = Interval::new(high_side, high_side)?.add(slack_point)?.high;

        let low_bound = Bound::new(lower, unit_exp);
        let high_bound = Bound::new(upper, unit_exp);
        if high_bound.cmp_bound(&largest) == Ordering::Greater {
            largest = high_bound;
        }
        bounds[index] = ElementBound {
            index: index as u8,
            low: low_bound,
            high: high_bound,
        };
    }
    Ok((bounds, largest))
}
