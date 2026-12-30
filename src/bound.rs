//! Certified bounds as exact dyadic numbers.
//!
//! A bound is an exact value `mantissa * 2^exp` with a signed `i128`
//! mantissa. Storing bounds this way keeps them exact for every magnitude
//! a quantized block can produce, including blocks whose scale is far below
//! the range a fixed-point denominator could express, and it keeps the
//! comparison of two bounds free of overflow.

use core::cmp::Ordering;

use crate::rational::Rational;

/// Capacity of the fixed-size hexadecimal text buffer.
const HEX_CAPACITY: usize = 48;

/// An exact, non-negative bound, carried as `mantissa * 2^exp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Bound {
    mantissa: i128,
    exp: i32,
}

impl Bound {
    /// The bound zero.
    pub const fn zero() -> Self {
        Bound {
            mantissa: 0,
            exp: 0,
        }
    }

    /// Build a bound from a mantissa and a binary exponent.
    ///
    /// The result is canonical: a non-zero mantissa is made odd, so every
    /// value has exactly one representation.
    pub fn new(mantissa: i128, exp: i32) -> Self {
        if mantissa == 0 {
            return Bound::zero();
        }
        let tz = mantissa.trailing_zeros();
        Bound {
            mantissa: mantissa >> tz,
            exp: exp.saturating_add(tz as i32),
        }
    }

    /// The bound's exact mantissa.
    pub const fn mantissa(&self) -> i128 {
        self.mantissa
    }

    /// The bound's exact binary exponent.
    pub const fn exp(&self) -> i32 {
        self.exp
    }

    /// True when the bound is exactly zero.
    pub const fn is_zero(&self) -> bool {
        self.mantissa == 0
    }

    /// The bound as an exact rational, when that rational fits in the
    /// crate's exact number type.
    pub fn to_rational(&self) -> Option<Rational> {
        if self.mantissa == 0 {
            return Some(Rational::zero());
        }
        if self.exp >= 0 {
            let shifted = self.mantissa.checked_shl(self.exp as u32)?;
            Some(Rational::from_i128(shifted))
        } else {
            let den = 1i128.checked_shl((-self.exp) as u32)?;
            Rational::new(self.mantissa, den).ok()
        }
    }

    /// Compare two bounds exactly.
    ///
    /// The comparison is done on the magnitudes first and the signs
    /// second, so that a bound with a small mantissa and a large exponent
    /// is not mistaken for a large one.
    pub fn cmp_bound(&self, other: &Self) -> Ordering {
        let magnitude = self.cmp_magnitude(other);
        if magnitude == Ordering::Equal {
            // Same magnitude: the sign decides, and zero is not negative.
            let mine = u8::from(self.mantissa < 0);
            let theirs = u8::from(other.mantissa < 0);
            return mine.cmp(&theirs);
        }
        match (self.mantissa < 0, other.mantissa < 0) {
            (false, false) => magnitude,
            (true, true) => magnitude.reverse(),
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
        }
    }

    /// Compare the magnitudes of two bounds, exactly.
    fn cmp_magnitude(&self, other: &Self) -> Ordering {
        if self.exp == other.exp {
            return self
                .mantissa
                .unsigned_abs()
                .cmp(&other.mantissa.unsigned_abs());
        }
        let (hi, lo, flipped) = if self.exp > other.exp {
            (self, other, false)
        } else {
            (other, self, true)
        };
        let k = (hi.exp - lo.exp) as u32;
        let order = if k >= 128 {
            // The larger exponent wins whatever the mantissas are.
            Ordering::Greater
        } else {
            match hi.mantissa.unsigned_abs().checked_shl(k) {
                Some(scaled) => scaled.cmp(&lo.mantissa.unsigned_abs()),
                None => Ordering::Greater,
            }
        };
        if flipped {
            order.reverse()
        } else {
            order
        }
    }

    /// The bound in the canonical hexadecimal text form.
    ///
    /// The text is a hexadecimal mantissa with a signed binary exponent,
    /// for example `0x1fp-3` or `-0x7p+4`.
    pub fn to_hex(&self) -> HexText {
        let mut text = HexText::new();
        let negative = self.mantissa < 0;
        let mut magnitude = self.mantissa.unsigned_abs();
        let mut digits = [0u8; 32];
        let mut count = 0usize;
        loop {
            digits[count] = hex_digit((magnitude & 0xf) as u8);
            magnitude >>= 4;
            count += 1;
            if magnitude == 0 {
                break;
            }
        }
        if negative {
            text.push(b'-');
        }
        text.push(b'0');
        text.push(b'x');
        for i in (0..count).rev() {
            text.push(digits[i]);
        }
        text.push(b'p');
        if self.exp < 0 {
            text.push(b'-');
        } else {
            text.push(b'+');
        }
        text.push_u64(self.exp.unsigned_abs() as u64);
        text
    }
}

/// The hexadecimal digit for a value below 16.
fn hex_digit(v: u8) -> u8 {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    HEX[v as usize]
}

/// A fixed-capacity string of ASCII text.
///
/// The crate allocates nothing, so every rendered value lives in a
/// fixed-size buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HexText {
    buf: [u8; HEX_CAPACITY],
    len: u8,
}

impl HexText {
    /// An empty text.
    pub const fn new() -> Self {
        HexText {
            buf: [0; HEX_CAPACITY],
            len: 0,
        }
    }

    /// The text as a string slice.
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len as usize]).expect("hex text is ASCII")
    }

    /// The text as bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len as usize]
    }

    /// True when the text is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Append one ASCII byte; overflow is dropped.
    fn push(&mut self, byte: u8) {
        if (self.len as usize) < HEX_CAPACITY {
            self.buf[self.len as usize] = byte;
            self.len += 1;
        }
    }

    /// Append the decimal digits of a number.
    fn push_u64(&mut self, mut value: u64) {
        let mut digits = [0u8; 20];
        let mut count = 0usize;
        loop {
            digits[count] = b'0' + (value % 10) as u8;
            value /= 10;
            count += 1;
            if value == 0 {
                break;
            }
        }
        for i in (0..count).rev() {
            self.push(digits[i]);
        }
    }
}

impl Default for HexText {
    fn default() -> Self {
        HexText::new()
    }
}

impl core::fmt::Display for HexText {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_forms_are_unique() {
        let a = Bound::new(12, -5);
        let b = Bound::new(3, -3);
        assert_eq!(a, b);
        assert_eq!(a.mantissa(), 3);
        assert_eq!(a.exp(), -3);
    }

    #[test]
    fn hex_text_is_readable() {
        assert_eq!(Bound::new(31, -3).to_hex().as_str(), "0x1fp-3");
        assert_eq!(Bound::new(-31, 4).to_hex().as_str(), "-0x1fp+4");
        assert_eq!(Bound::zero().to_hex().as_str(), "0x0p+0");
    }

    #[test]
    fn comparisons_are_exact() {
        assert_eq!(
            Bound::new(1, 0).cmp_bound(&Bound::new(1, -1)),
            Ordering::Greater
        );
        assert_eq!(
            Bound::new(1, 0).cmp_bound(&Bound::new(2, -1)),
            Ordering::Equal
        );
        // 3 * 2^-1 is 1.5, which is greater than 1.
        assert_eq!(
            Bound::new(3, -1).cmp_bound(&Bound::new(1, 0)),
            Ordering::Greater
        );
    }

    #[test]
    fn rational_conversion_round_trips() {
        let b = Bound::new(3, -2);
        assert_eq!(b.to_rational().unwrap(), Rational::new(3, 4).unwrap());
    }
}
