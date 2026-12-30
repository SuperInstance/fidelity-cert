//! An independent ground-truth harness for the certificate tests.
//!
//! Nothing in this module is shared with the crate under test: the exact
//! arithmetic, the binary16 and binary32 expansion, the block parser and
//! the pseudo-random source are all written here, so that a mistake in the
//! crate's own arithmetic cannot hide behind the same mistake in the
//! check.

use fidelity_cert::{Bound, QuantKind};

/// A fixed-seed SplitMix64 source.
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// A source with the given seed.
    pub fn new(seed: u64) -> Self {
        SplitMix64 { state: seed }
    }

    /// The next 64 bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// The next value in `[0, 1)`.
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

/// An exact dyadic rational, `num / den` with `den` a positive power of two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rat {
    /// The numerator.
    pub num: i128,
    /// The denominator, always a positive power of two.
    pub den: i128,
}

impl Rat {
    /// Build `num / den`, reducing by the power of two in the numerator.
    pub fn new(num: i128, den: i128) -> Rat {
        debug_assert!(den > 0 && (den & (den - 1)) == 0);
        if num == 0 {
            return Rat { num: 0, den: 1 };
        }
        let mut n = num;
        let mut d = den;
        while n % 2 == 0 && d % 2 == 0 {
            n /= 2;
            d /= 2;
        }
        Rat { num: n, den: d }
    }

    /// The exact value of a binary32 bit pattern.
    pub fn from_f32_bits(bits: u32) -> Rat {
        let negative = bits & 0x8000_0000 != 0;
        let exp = ((bits >> 23) & 0xff) as i32;
        let mant = (bits & 0x007f_ffff) as i128;
        assert!(exp != 0xff, "the harness only handles finite values");
        assert!(
            exp != 0 || mant == 0,
            "the harness only handles normal binary32 values"
        );
        if exp == 0 {
            return Rat { num: 0, den: 1 };
        }
        let significand = (1i128 << 23) + mant;
        let exponent = exp - 150;
        let magnitude = if exponent >= 0 {
            Rat {
                num: significand << exponent,
                den: 1,
            }
        } else {
            Rat::new(significand, 1i128 << (-exponent))
        };
        if negative {
            Rat {
                num: -magnitude.num,
                den: magnitude.den,
            }
        } else {
            magnitude
        }
    }

    /// The exact value of a binary16 bit pattern.
    pub fn from_f16_bits(bits: u16) -> Rat {
        let negative = bits & 0x8000 != 0;
        let exp = ((bits >> 10) & 0x1f) as i32;
        let mant = (bits & 0x03ff) as i128;
        assert!(exp != 0x1f, "the harness only handles finite values");
        let magnitude = if exp == 0 {
            Rat::new(mant, 1i128 << 24)
        } else {
            let significand = (1i128 << 10) + mant;
            let exponent = exp - 25;
            if exponent >= 0 {
                Rat {
                    num: significand << exponent,
                    den: 1,
                }
            } else {
                Rat::new(significand, 1i128 << (-exponent))
            }
        };
        if negative {
            Rat {
                num: -magnitude.num,
                den: magnitude.den,
            }
        } else {
            magnitude
        }
    }

    /// The exact distance between two values.
    pub fn abs_diff(a: Rat, b: Rat) -> Rat {
        let den = a.den.max(b.den);
        let left = a.num * (den / a.den);
        let right = b.num * (den / b.den);
        Rat {
            num: (left - right).abs(),
            den,
        }
    }

    /// The value as a double, for the floating-point cross-check.
    pub fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }
}

/// A certified bound, read back as an exact rational.
pub fn bound_value(bound: &Bound) -> Rat {
    if bound.exp() >= 0 {
        Rat {
            num: bound.mantissa() << bound.exp(),
            den: 1,
        }
    } else {
        Rat::new(bound.mantissa(), 1i128 << (-bound.exp()))
    }
}

/// True when `bound` is not greater than `value`.
///
/// Both sides are exact; the comparison is done in `u128` so that it never
/// rounds.
pub fn bound_le(bound: &Bound, value: Rat) -> bool {
    let bound_num = bound.mantissa();
    let bound_exp = bound.exp();
    let bound_den = if bound_exp >= 0 {
        1u128
    } else {
        1u128 << (-bound_exp as u64)
    };
    let bound_scale = if bound_exp >= 0 {
        (bound_num as u128) << bound_exp as u64
    } else {
        bound_num as u128
    };
    // bound <= value  <=>  bound_scale * value.den <= value.num * bound_den
    bound_scale * (value.den as u128) <= (value.num as u128) * bound_den
}

/// True when `value` is not greater than `bound`.
///
/// Both sides are exact; the comparison is done in `u128` so that it never
/// rounds.
pub fn value_le(bound: &Bound, value: Rat) -> bool {
    debug_assert!(value.num >= 0);
    let bound_num = bound.mantissa();
    let bound_exp = bound.exp();
    let bound_den = if bound_exp >= 0 {
        1u128
    } else {
        1u128 << (-bound_exp as u64)
    };
    let bound_scale = if bound_exp >= 0 {
        (bound_num as u128) << bound_exp as u64
    } else {
        bound_num as u128
    };
    // value <= bound  <=>  value.num * bound_den <= bound_scale * value.den
    (value.num as u128) * bound_den <= bound_scale * (value.den as u128)
}

/// The block's stored parameters, parsed independently of the crate.
pub struct Parsed {
    /// The scale, exactly.
    pub scale: Rat,
    /// The minimum, exactly (zero for the symmetric kinds).
    pub min: Rat,
    /// The 32 codes.
    pub codes: [i32; 32],
}

/// Parse a block's bytes with this harness's own reader.
pub fn parse_block(kind: QuantKind, bytes: &[u8]) -> Parsed {
    let scale = Rat::from_f16_bits(u16::from_le_bytes([bytes[0], bytes[1]]));
    let mut min = Rat { num: 0, den: 1 };
    let mut codes = [0i32; 32];
    let has_min = kind.has_min();
    if has_min {
        min = Rat::from_f16_bits(u16::from_le_bytes([bytes[2], bytes[3]]));
    }
    let nibble_start = match kind {
        QuantKind::Q4_0 => 2,
        QuantKind::Q4_1 => 4,
        QuantKind::Q5_0 => 6,
        QuantKind::Q5_1 => 8,
        QuantKind::Q8_0 => 6,
    };
    match kind {
        QuantKind::Q8_0 => {
            for (index, slot) in codes.iter_mut().enumerate() {
                *slot = bytes[2 + index] as i8 as i32;
            }
        }
        QuantKind::Q5_0 | QuantKind::Q5_1 => {
            let high = u32::from_le_bytes([
                bytes[nibble_start - 4],
                bytes[nibble_start - 3],
                bytes[nibble_start - 2],
                bytes[nibble_start - 1],
            ]);
            for pair in 0..16 {
                let byte = bytes[nibble_start + pair];
                codes[2 * pair] = (byte & 0x0f) as i32 | (((high >> (2 * pair)) & 1) as i32) << 4;
                codes[2 * pair + 1] =
                    (byte >> 4) as i32 | (((high >> (2 * pair + 1)) & 1) as i32) << 4;
            }
        }
        QuantKind::Q4_0 | QuantKind::Q4_1 => {
            for pair in 0..16 {
                let byte = bytes[nibble_start + pair];
                codes[2 * pair] = (byte & 0x0f) as i32;
                codes[2 * pair + 1] = (byte >> 4) as i32;
            }
        }
    }
    Parsed { scale, min, codes }
}

/// The exact value a decoder reconstructs for one code.
pub fn reconstruct(kind: QuantKind, parsed: &Parsed, index: usize) -> Rat {
    let code = parsed.codes[index] as i128;
    if kind.is_asymmetric() {
        let product = Rat::new(parsed.scale.num * code, parsed.scale.den);
        let den = product.den.max(parsed.min.den);
        Rat::new(
            product.num * (den / product.den) + parsed.min.num * (den / parsed.min.den),
            den,
        )
    } else {
        let adjusted = code - kind.offset() as i128;
        Rat::new(parsed.scale.num * adjusted, parsed.scale.den)
    }
}

/// Round a binary32 value to binary16, nearest with ties to even.
pub fn f32_to_f16_bits(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = (bits & 0x007f_ffff) as i32;
    if exp == 0xff {
        return sign | 0x7c00;
    }
    if exp == 0 {
        // Binary32 subnormals are far below the binary16 subnormal step.
        return sign;
    }
    let unbiased = exp - 127;
    if unbiased > 15 {
        return sign | 0x7c00;
    }
    if unbiased < -14 {
        // Subnormal binary16: step 2^-24.
        let scaled = (mant as i64) | (1i64 << 23);
        let shift = (-unbiased - 14) as u32;
        let mut m = scaled >> shift;
        let rem = scaled & ((1i64 << shift) - 1);
        let half = 1i64 << (shift - 1);
        if rem > half || (rem == half && m % 2 == 1) {
            m += 1;
        }
        if m >= 1024 {
            return sign | 0x0400;
        }
        return sign | m as u16;
    }
    let mut m = mant;
    let mut e = unbiased;
    let round_bit = 0x1000;
    if m & round_bit != 0 {
        let lower = m & 0xfff;
        m >>= 13;
        if lower > 0x1000 || (lower == 0x1000 && m % 2 == 1) {
            m += 1;
            if m == 0x400 {
                m = 0;
                e += 1;
                if e > 15 {
                    return sign | 0x7c00;
                }
            }
        }
    } else {
        m >>= 13;
    }
    sign | (((e + 15) as u16) << 10) | m as u16
}
