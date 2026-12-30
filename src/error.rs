//! Typed failures for the certificate path.

use core::fmt;

use crate::format::QuantKind;

/// Every failure the crate reports.
///
/// The crate never wraps silently and never returns a partial certificate:
/// a failed operation returns one of these values and leaves no output
/// behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CertError {
    /// The block byte string had the wrong length for its kind.
    BadBlockLength {
        /// Block length the kind requires.
        expected: usize,
        /// Block length that was supplied.
        got: usize,
    },
    /// The value slice had the wrong length for a block.
    BadValueCount {
        /// Number of values a block holds.
        expected: usize,
        /// Number of values that were supplied.
        got: usize,
    },
    /// An exact integer computation left the `i128` range.
    Overflow,
    /// A division or an interval division had a zero divisor.
    DivByZero,
    /// A floating-point pattern was not finite (infinity or NaN).
    NotFinite,
    /// A value could not be represented as a finite binary16 number.
    F16OutOfRange,
    /// The certificate's kind does not match the kind under verification.
    KindMismatch {
        /// Kind the certificate claims.
        expected: QuantKind,
        /// Kind that was supplied.
        got: QuantKind,
    },
    /// The certificate's block digest does not match the block bytes.
    DigestMismatch,
    /// The certificate names a different scale than the block stores.
    ScaleMismatch,
    /// A per-element bound in the certificate differs from the recomputed one.
    BoundMismatch {
        /// Index of the element whose bound differs.
        index: usize,
    },
    /// The certificate's maximum bound differs from the recomputed one.
    MaxBoundMismatch,
    /// The certificate's maximum-bound text does not render its maximum bound.
    MaxBoundTextMismatch,
}

impl From<interval_core::IntervalError> for CertError {
    fn from(error: interval_core::IntervalError) -> Self {
        match error {
            interval_core::IntervalError::DivByZero => CertError::DivByZero,
            interval_core::IntervalError::Inconsistent => CertError::Overflow,
            _ => CertError::Overflow,
        }
    }
}

impl fmt::Display for CertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CertError::BadBlockLength { expected, got } => {
                write!(
                    f,
                    "block length {got} does not match the required {expected}"
                )
            }
            CertError::BadValueCount { expected, got } => {
                write!(
                    f,
                    "value count {got} does not match the required {expected}"
                )
            }
            CertError::Overflow => f.write_str("exact arithmetic left the i128 range"),
            CertError::DivByZero => f.write_str("division by zero"),
            CertError::NotFinite => f.write_str("value is not finite"),
            CertError::F16OutOfRange => f.write_str("value is outside the finite binary16 range"),
            CertError::KindMismatch { expected, got } => {
                write!(f, "certificate kind {expected:?} does not match {got:?}")
            }
            CertError::DigestMismatch => f.write_str("block digest does not match the block bytes"),
            CertError::ScaleMismatch => {
                f.write_str("certificate names a different scale than the block stores")
            }
            CertError::BoundMismatch { index } => {
                write!(
                    f,
                    "certified bound at element {index} does not match the recomputed one"
                )
            }
            CertError::MaxBoundMismatch => {
                f.write_str("certified maximum bound does not match the recomputed one")
            }
            CertError::MaxBoundTextMismatch => {
                f.write_str("certified maximum bound text does not render the maximum bound")
            }
        }
    }
}
