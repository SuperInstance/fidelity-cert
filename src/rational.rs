//! Exact rational arithmetic on `i128` pairs.
//!
//! Nothing in the certificate path is allowed to touch a floating-point
//! unit, so every quantity the bound is built from is carried as an exact
//! rational: a signed `i128` numerator over a positive `i128` denominator,
//! always in lowest terms.
//!
//! The comparison routine is exact for *any* pair of fractions and never
//! forms a product that could overflow: it compares the two continued
//! fraction expansions instead of cross-multiplying.

use core::cmp::Ordering;

use crate::error::CertError;

/// Greatest common divisor of two non-negative `u128` values.
fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

/// An exact rational number `num / den`.
///
/// Invariants: `den > 0` and `gcd(|num|, den) == 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rational {
    num: i128,
    den: i128,
}

impl Rational {
    /// The exact number zero.
    pub const fn zero() -> Self {
        Rational { num: 0, den: 1 }
    }

    /// The exact number one.
    pub const fn one() -> Self {
        Rational { num: 1, den: 1 }
    }

    /// The exact integer `v`.
    pub const fn from_i128(v: i128) -> Self {
        Rational { num: v, den: 1 }
    }

    /// Build `num / den` in lowest terms.
    ///
    /// Returns [`CertError::DivByZero`] for a zero denominator and
    /// [`CertError::Overflow`] when the sign cannot be moved onto the
    /// numerator.
    pub fn new(num: i128, den: i128) -> Result<Self, CertError> {
        if den == 0 {
            return Err(CertError::DivByZero);
        }
        let (mut n, mut d) = (num, den);
        if d < 0 {
            n = n.checked_neg().ok_or(CertError::Overflow)?;
            d = d.checked_neg().ok_or(CertError::Overflow)?;
        }
        let g = gcd(n.unsigned_abs(), d as u128);
        if g > 1 {
            n /= g as i128;
            d /= g as i128;
        }
        Ok(Rational { num: n, den: d })
    }

    /// Build `num / den` from `i64` parts, in lowest terms.
    pub fn from_ratio(num: i64, den: i64) -> Result<Self, CertError> {
        Rational::new(num as i128, den as i128)
    }

    /// The exact numerator.
    pub const fn num(&self) -> i128 {
        self.num
    }

    /// The exact denominator (always positive).
    pub const fn den(&self) -> i128 {
        self.den
    }

    /// True when the value is exactly zero.
    pub const fn is_zero(&self) -> bool {
        self.num == 0
    }

    /// True when the value is negative.
    pub const fn is_negative(&self) -> bool {
        self.num < 0
    }

    /// The absolute value.
    pub fn abs(&self) -> Self {
        if self.num < 0 {
            Rational {
                num: -self.num,
                den: self.den,
            }
        } else {
            *self
        }
    }

    /// The additive inverse.
    pub fn neg(&self) -> Self {
        Rational {
            num: -self.num,
            den: self.den,
        }
    }

    /// Exact sum.
    pub fn add(&self, other: &Self) -> Result<Self, CertError> {
        let g = gcd(self.den as u128, other.den as u128) as i128;
        let d1 = self.den / g;
        let d2 = other.den / g;
        let left = self.num.checked_mul(d2).ok_or(CertError::Overflow)?;
        let right = other.num.checked_mul(d1).ok_or(CertError::Overflow)?;
        let num = left.checked_add(right).ok_or(CertError::Overflow)?;
        let den = d1
            .checked_mul(d2)
            .ok_or(CertError::Overflow)?
            .checked_mul(g)
            .ok_or(CertError::Overflow)?;
        Rational::new(num, den)
    }

    /// Exact difference.
    pub fn sub(&self, other: &Self) -> Result<Self, CertError> {
        self.add(&other.neg())
    }

    /// Exact product.
    pub fn mul(&self, other: &Self) -> Result<Self, CertError> {
        let g1 = gcd(self.num.unsigned_abs(), other.den as u128) as i128;
        let g2 = gcd(other.num.unsigned_abs(), self.den as u128) as i128;
        let num = (self.num / g1)
            .checked_mul(other.num / g2)
            .ok_or(CertError::Overflow)?;
        let den = (self.den / g2)
            .checked_mul(other.den / g1)
            .ok_or(CertError::Overflow)?;
        Rational::new(num, den)
    }

    /// Exact quotient; a zero divisor is [`CertError::DivByZero`].
    pub fn div(&self, other: &Self) -> Result<Self, CertError> {
        if other.is_zero() {
            return Err(CertError::DivByZero);
        }
        let inv = Rational {
            num: other.den,
            den: other.num,
        };
        self.mul(&inv)
    }

    /// Exact product with an integer.
    pub fn mul_int(&self, k: i128) -> Result<Self, CertError> {
        Rational::new(
            self.num.checked_mul(k).ok_or(CertError::Overflow)?,
            self.den,
        )
    }

    /// Exact quotient by an integer.
    pub fn div_int(&self, k: i128) -> Result<Self, CertError> {
        if k == 0 {
            return Err(CertError::DivByZero);
        }
        Rational::new(
            self.num,
            self.den.checked_mul(k).ok_or(CertError::Overflow)?,
        )
    }

    /// Exact comparison, with no overflow and no floating point.
    pub fn cmp_rational(&self, other: &Self) -> Ordering {
        match (self.is_negative(), other.is_negative()) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ => {
                let ord = cmp_pos(
                    self.num.unsigned_abs(),
                    self.den as u128,
                    other.num.unsigned_abs(),
                    other.den as u128,
                );
                if self.is_negative() {
                    ord.reverse()
                } else {
                    ord
                }
            }
        }
    }

    /// The largest integer that is not greater than the value.
    pub fn floor(&self) -> i128 {
        self.num.div_euclid(self.den)
    }

    /// The smallest integer that is not less than the value.
    pub fn ceil(&self) -> i128 {
        let q = self.num.div_euclid(self.den);
        if self.num.rem_euclid(self.den) == 0 {
            q
        } else {
            q.checked_add(1).unwrap_or(q)
        }
    }

    /// Round to the nearest integer, ties to even.
    ///
    /// This is the rounding rule the encoder applies when it maps a value
    /// onto a block code; see the crate documentation for why this rule was
    /// chosen and what it does not promise.
    pub fn round_ties_even(&self) -> Result<i128, CertError> {
        let q = self.floor();
        let r = self.num.rem_euclid(self.den);
        let twice = (r as u128) * 2;
        let den = self.den as u128;
        if twice > den {
            return q.checked_add(1).ok_or(CertError::Overflow);
        }
        if twice == den && q % 2 != 0 {
            // Exactly half way: the tie goes to the even neighbour.
            return q.checked_add(1).ok_or(CertError::Overflow);
        }
        Ok(q)
    }

    /// True when the denominator is a power of two.
    pub fn is_dyadic(&self) -> bool {
        self.den > 0 && (self.den & (self.den - 1)) == 0
    }
}

/// Compare `a / b` with `c / d` for non-negative `a`, `c` and positive
/// `b`, `d`.
///
/// The two fractions are compared through their continued fraction
/// expansions, so no product `a * d` or `c * b` is ever formed and the
/// comparison cannot overflow.
fn cmp_pos(a: u128, b: u128, c: u128, d: u128) -> Ordering {
    if b == d {
        return a.cmp(&c);
    }
    let q1 = a / b;
    let q2 = c / d;
    if q1 != q2 {
        return q1.cmp(&q2);
    }
    let r1 = a % b;
    let r2 = c % d;
    if r1 == 0 && r2 == 0 {
        return Ordering::Equal;
    }
    if r1 == 0 {
        return Ordering::Less;
    }
    if r2 == 0 {
        return Ordering::Greater;
    }
    // `r1 / b` against `r2 / d` is the reverse of `b / r1` against
    // `d / r2`; recursing on the inverted pair shrinks every part.
    cmp_pos(b, r1, d, r2).reverse()
}

/// Exact power of two, as a rational.
pub(crate) fn pow2(exp: i32) -> Rational {
    if exp >= 0 {
        Rational::from_i128(1i128 << exp)
    } else {
        Rational::new(1, 1i128 << (-exp)).expect("power of two denominator is positive")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_sign_and_gcd() {
        let r = Rational::new(6, -8).unwrap();
        assert_eq!(r.num(), -3);
        assert_eq!(r.den(), 4);
        assert_eq!(Rational::new(0, 5).unwrap(), Rational::zero());
    }

    #[test]
    fn arithmetic_is_exact() {
        let a = Rational::new(1, 3).unwrap();
        let b = Rational::new(1, 6).unwrap();
        assert_eq!(a.add(&b).unwrap(), Rational::new(1, 2).unwrap());
        assert_eq!(a.sub(&b).unwrap(), Rational::new(1, 6).unwrap());
        assert_eq!(a.mul(&b).unwrap(), Rational::new(1, 18).unwrap());
        assert_eq!(a.div(&b).unwrap(), Rational::new(2, 1).unwrap());
    }

    #[test]
    fn comparison_is_exact_without_overflow() {
        // Near the top of the i128 range, where cross-multiplication would overflow.
        let big = Rational::new(i128::MAX, 1).unwrap();
        let slightly_less = Rational::new(i128::MAX - 1, 1).unwrap();
        assert_eq!(big.cmp_rational(&slightly_less), Ordering::Greater);
        let half = Rational::new(1, 2).unwrap();
        let third = Rational::new(1, 3).unwrap();
        assert_eq!(half.cmp_rational(&third), Ordering::Greater);
        assert_eq!(third.cmp_rational(&half), Ordering::Less);
        assert_eq!(third.cmp_rational(&third), Ordering::Equal);
        assert_eq!(
            Rational::new(-1, 3).unwrap().cmp_rational(&third),
            Ordering::Less
        );
        assert_eq!(
            Rational::new(-1, 3)
                .unwrap()
                .cmp_rational(&Rational::new(-1, 2).unwrap()),
            Ordering::Greater
        );
    }

    #[test]
    fn comparison_agrees_with_a_brute_force_sweep() {
        // Small fractions, checked against exact cross-multiplication.
        for n1 in 0..12i128 {
            for d1 in 1..12i128 {
                for n2 in 0..12i128 {
                    for d2 in 1..12i128 {
                        let a = Rational::new(n1, d1).unwrap();
                        let b = Rational::new(n2, d2).unwrap();
                        let expect = (n1 * d2).cmp(&(n2 * d1));
                        assert_eq!(a.cmp_rational(&b), expect, "{a:?} vs {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn rounds_ties_to_even() {
        assert_eq!(Rational::new(5, 2).unwrap().round_ties_even().unwrap(), 2);
        assert_eq!(Rational::new(7, 2).unwrap().round_ties_even().unwrap(), 4);
        assert_eq!(Rational::new(-5, 2).unwrap().round_ties_even().unwrap(), -2);
        assert_eq!(Rational::new(-7, 2).unwrap().round_ties_even().unwrap(), -4);
        assert_eq!(Rational::new(4, 2).unwrap().round_ties_even().unwrap(), 2);
        assert_eq!(Rational::new(5, 3).unwrap().round_ties_even().unwrap(), 2);
    }

    #[test]
    fn floor_and_ceil_handle_negatives() {
        let v = Rational::new(-7, 2).unwrap();
        assert_eq!(v.floor(), -4);
        assert_eq!(v.ceil(), -3);
    }
}
