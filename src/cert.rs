//! The certificate: a digest-bound statement of the error a quantized
//! block introduces.
//!
//! A certificate names the block it is about (by kind and by SHA-256
//! digest), and for every element of that block it states an interval that
//! contains the error the block introduces: the distance between the value
//! that was written and the value a decoder reconstructs from the stored
//! bytes.
//!
//! The intervals are computed with exact arithmetic. The scale and the
//! minimum are read out of the block as binary16 patterns and expanded to
//! exact rationals; the decoder's own floating-point rounding is bounded
//! by half a unit in the last place per arithmetic step; and the interval
//! arithmetic itself is done with outward rounding, so the stated interval
//! always contains the true error.

use crate::block::{self, BlockBytes, BlockParams};
use crate::bound::{Bound, HexText};
use crate::error::CertError;
use crate::format::{DestFormat, QuantKind, BLOCK_VALUES};
use crate::rational::Rational;
use crate::sha256::sha256;

/// The certified error interval of one element of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementBound {
    /// Index of the element inside its block.
    pub index: u8,
    /// Lower end of the certified error interval.
    pub low: Bound,
    /// Upper end of the certified error interval.
    pub high: Bound,
}

impl ElementBound {
    /// A zero bound for element zero.
    pub const fn zero() -> Self {
        ElementBound {
            index: 0,
            low: Bound::zero(),
            high: Bound::zero(),
        }
    }
}

/// A certificate for one quantized block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Certificate {
    /// The format of the block this certificate is about.
    pub kind: QuantKind,
    /// SHA-256 of the block bytes the certificate was computed from.
    pub block_digest: [u8; 32],
    /// The block scale, as its binary16 bit pattern.
    pub scale_bits: u16,
    /// The certified interval of every element of the block.
    pub elements: [ElementBound; BLOCK_VALUES],
    /// The largest certified bound over all elements.
    pub max_bound: Bound,
    /// The largest certified bound, in hexadecimal text form.
    pub max_bound_hex: HexText,
}

impl Certificate {
    /// The certified interval of one element.
    pub fn element(&self, index: usize) -> Option<&ElementBound> {
        self.elements.get(index)
    }
}

/// A block and the certificate that describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedBlock {
    /// The stored bytes of the block.
    pub bytes: BlockBytes,
    /// The certificate for those bytes.
    pub certificate: Certificate,
}

/// The outcome of a successful verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verification {
    /// The largest certified bound, recomputed and confirmed.
    pub max_bound: Bound,
    /// The largest certified bound in hexadecimal text form.
    pub max_bound_hex: HexText,
    /// How many element intervals were checked.
    pub elements_checked: usize,
}

/// Encode a block of values and certify the error it introduces.
///
/// The values are the original, unquantized values of the block. The
/// returned bytes are the block in the requested format; the returned
/// certificate states, for every element, an interval that contains the
/// error that block introduces.
pub fn encode_block(
    kind: QuantKind,
    values: &[Rational],
    dest: DestFormat,
) -> Result<EncodedBlock, CertError> {
    let params = block::encode_params(kind, values)?;
    let bytes = block::serialize(kind, &params);
    let certificate = build_certificate(kind, &params, bytes.as_slice(), values, dest)?;
    Ok(EncodedBlock { bytes, certificate })
}

/// Certify an existing block against the original values it was built from.
///
/// The block is parsed, not trusted: the certificate follows from the
/// stored bytes alone.
pub fn certify_block(
    kind: QuantKind,
    bytes: &[u8],
    values: &[Rational],
    dest: DestFormat,
) -> Result<Certificate, CertError> {
    let params = block::parse(kind, bytes)?;
    build_certificate(kind, &params, bytes, values, dest)
}

/// Re-check a certificate against the block and the original values.
///
/// The check is complete: the digest must match the block, and every
/// certified interval must be exactly the interval the crate recomputes
/// from the same block and the same values.
pub fn verify_certificate(
    certificate: &Certificate,
    kind: QuantKind,
    bytes: &[u8],
    values: &[Rational],
    dest: DestFormat,
) -> Result<Verification, CertError> {
    if certificate.kind != kind {
        return Err(CertError::KindMismatch {
            expected: certificate.kind,
            got: kind,
        });
    }
    if sha256(bytes) != certificate.block_digest {
        return Err(CertError::DigestMismatch);
    }
    let recomputed = certify_block(kind, bytes, values, dest)?;
    if recomputed.scale_bits != certificate.scale_bits {
        return Err(CertError::ScaleMismatch);
    }
    for (index, (stored, fresh)) in certificate
        .elements
        .iter()
        .zip(recomputed.elements.iter())
        .enumerate()
    {
        if stored.index != fresh.index || stored.low != fresh.low || stored.high != fresh.high {
            return Err(CertError::BoundMismatch { index });
        }
    }
    if recomputed.max_bound != certificate.max_bound {
        return Err(CertError::MaxBoundMismatch);
    }
    if recomputed.max_bound_hex != certificate.max_bound_hex {
        return Err(CertError::MaxBoundTextMismatch);
    }
    if certificate.max_bound_hex.as_str() != certificate.max_bound.to_hex().as_str() {
        return Err(CertError::MaxBoundTextMismatch);
    }
    Ok(Verification {
        max_bound: recomputed.max_bound,
        max_bound_hex: recomputed.max_bound_hex,
        elements_checked: BLOCK_VALUES,
    })
}

/// Assemble a certificate from parsed block parameters.
fn build_certificate(
    kind: QuantKind,
    params: &BlockParams,
    bytes: &[u8],
    values: &[Rational],
    dest: DestFormat,
) -> Result<Certificate, CertError> {
    let (elements, max_bound) = block::element_bounds(kind, params, values, dest)?;
    Ok(Certificate {
        kind,
        block_digest: sha256(bytes),
        scale_bits: params.scale_bits,
        elements,
        max_bound,
        max_bound_hex: max_bound.to_hex(),
    })
}
