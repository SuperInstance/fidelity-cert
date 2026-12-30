//! `fidelity-cert`: certified bounds for quantized-weight error.
//!
//! Quantizing a weight tensor does not just move it; it decides, once and
//! for all, how far the stored value can be from the value that was
//! written. This crate turns that gap from a displayed number into a
//! *certificate*: for one quantized block it returns, for every element, an
//! interval that provably contains the error the block introduces, and it
//! can re-check that interval later against the same bytes.
//!
//! # What the crate does
//!
//! - [`encode_block`] encodes 32 values into a block of the requested
//!   format and returns the block's bytes together with a certificate.
//! - [`certify_block`] certifies a block that already exists, by reading it
//!   back: the certificate follows from the stored bytes, not from the
//!   encoder's intentions.
//! - [`verify_certificate`] re-checks a certificate against the block and
//!   the original values, element by element.
//! - [`format`]: the block layouts — `Q4_0`, `Q4_1`, `Q5_0`, `Q5_1` and
//!   `Q8_0` — as public format facts.
//! - [`rational`]: exact rational arithmetic, and [`float`] exact binary16
//!   and binary32 expansion.
//! - [`sha256`]: streaming SHA-256 from FIPS 180-4; no heap.
//!
//! # How the bound is computed
//!
//! The bound path contains no floating-point arithmetic at all.
//!
//! 1. The scale and the minimum are read from the block as binary16 bit
//!    patterns and expanded to exact rationals. A binary16 value is a
//!    dyadic rational, so its expansion is exact: no rounding happens
//!    between the stored bits and the bound.
//! 2. The value a decoder reconstructs for each code is computed exactly,
//!    in rational arithmetic.
//! 3. The decoder's own arithmetic is allowed to round. Each step — the
//!    multiplication by the stored scale, and, for the asymmetric formats,
//!    the addition of the stored minimum — is bounded by half a unit in the
//!    last place of the format the values are materialised in. That slack
//!    is what widens the certified interval.
//! 4. The interval itself is computed with outward rounding, in a scaled
//!    integer domain whose unit is `2^-32` of the block scale, using the
//!    interval arithmetic of `interval-core`.
//!
//! # What the crate does not do
//!
//! It does not read or write GGUF files, it does not touch a running
//! inference engine, and it does not certify the K-quant super-block
//! formats (`Q4_K` and friends) — see the crate README for the 0.2 plan and
//! for the limits that apply today.
//!
//! # Example
//!
//! ```
//! use fidelity_cert::{encode_block, verify_certificate, DestFormat, QuantKind, Rational};
//!
//! let values: Vec<Rational> = (0..32)
//!     .map(|i| Rational::from_ratio(i as i64 - 16, 8).unwrap())
//!     .collect();
//!
//! let encoded = encode_block(QuantKind::Q4_0, &values, DestFormat::F32).unwrap();
//! assert_eq!(encoded.bytes.len(), 18);
//!
//! let verified = verify_certificate(
//!     &encoded.certificate,
//!     QuantKind::Q4_0,
//!     encoded.bytes.as_slice(),
//!     &values,
//!     DestFormat::F32,
//! )
//! .unwrap();
//! assert_eq!(verified.elements_checked, 32);
//! ```

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod block;
pub mod bound;
pub mod cert;
pub mod error;
pub mod float;
pub mod format;
pub mod rational;
pub mod sha256;

pub use block::{BlockBytes, BlockParams};
pub use bound::{Bound, HexText};
pub use cert::{
    certify_block, encode_block, verify_certificate, Certificate, ElementBound, EncodedBlock,
    Verification,
};
pub use error::CertError;
pub use format::{DestFormat, QuantKind, BLOCK_VALUES};
pub use rational::Rational;
