//! The quantized block formats this crate certifies.
//!
//! # Block layouts (public format facts)
//!
//! A GGUF tensor of a quantized type stores a stream of fixed-size blocks.
//! Each block holds 32 values. The layouts below are the public storage
//! formats, re-described here in this crate's own words; the naming
//! (`Q4_0`, `Q4_1`, `Q5_0`, `Q5_1`, `Q8_0`) and the meaning of each field
//! are format facts, not implementation choices of this crate.
//!
//! - `Q4_0` — 18 bytes. A binary16 scale, then 16 bytes of packed 4-bit
//!   codes: value `j` lives in byte `j / 2`, in the low nibble when `j` is
//!   even and in the high nibble when `j` is odd. A code is interpreted
//!   relative to the fixed offset 8, so the code range `0..=15` covers the
//!   value range `-8..=7`.
//! - `Q4_1` — 20 bytes. A binary16 scale, a binary16 minimum, then the same
//!   16 bytes of packed 4-bit codes. A code is interpreted as
//!   `code * scale + minimum`, with the code range `0..=15`.
//! - `Q5_0` — 22 bytes. A binary16 scale, then a 4-byte little-endian bit
//!   plane whose bit `j` is the high bit of code `j`, then 16 bytes of
//!   packed low nibbles. The code range is `0..=31` around the fixed offset
//!   16, covering `-16..=15`.
//! - `Q5_1` — 24 bytes. A binary16 scale, a binary16 minimum, the 4-byte
//!   high-bit plane, then the 16 bytes of packed low nibbles. The code range
//!   is `0..=31`, interpreted as `code * scale + minimum`.
//! - `Q8_0` — 34 bytes. A binary16 scale, then 32 signed bytes, one per
//!   value, each a two's-complement code in `-127..=127`.
//!
//! # What this crate chooses
//!
//! The *encoder* in this crate is one encoder among the many that can
//! produce such a block. The rules it follows — how the scale and the
//! minimum are derived from a block of values, and how a value is mapped
//! onto a code — are this crate's own design and are documented where they
//! are implemented. The *certificate* does not depend on those rules: it is
//! derived from the stored bytes, so it certifies any block of these
//! formats, whoever produced it.

/// Number of values in one quantized block.
pub const BLOCK_VALUES: usize = 32;

/// A quantized block format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QuantKind {
    /// 4-bit, symmetric around a fixed offset of 8.
    Q4_0,
    /// 4-bit, asymmetric: a scale and a minimum.
    Q4_1,
    /// 5-bit, symmetric around a fixed offset of 16.
    Q5_0,
    /// 5-bit, asymmetric: a scale and a minimum.
    Q5_1,
    /// 8-bit signed, with a scale.
    Q8_0,
}

impl QuantKind {
    /// The byte length of one block of this kind.
    pub const fn block_len(self) -> usize {
        match self {
            QuantKind::Q4_0 => 18,
            QuantKind::Q4_1 => 20,
            QuantKind::Q5_0 => 22,
            QuantKind::Q5_1 => 24,
            QuantKind::Q8_0 => 34,
        }
    }

    /// The number of bits one code occupies.
    pub const fn code_bits(self) -> u32 {
        match self {
            QuantKind::Q4_0 | QuantKind::Q4_1 => 4,
            QuantKind::Q5_0 | QuantKind::Q5_1 => 5,
            QuantKind::Q8_0 => 8,
        }
    }

    /// The smallest code this kind can store.
    ///
    /// Only the 8-bit kind stores signed codes; the narrower kinds store
    /// an unsigned code and carry their offset in the format.
    pub const fn code_min(self) -> i32 {
        match self {
            QuantKind::Q8_0 => -127,
            QuantKind::Q4_0 | QuantKind::Q4_1 | QuantKind::Q5_0 | QuantKind::Q5_1 => 0,
        }
    }

    /// The largest code this kind can store.
    pub const fn code_max(self) -> i32 {
        match self {
            QuantKind::Q4_0 | QuantKind::Q4_1 => 15,
            QuantKind::Q5_0 | QuantKind::Q5_1 => 31,
            QuantKind::Q8_0 => 127,
        }
    }

    /// The fixed offset a symmetric kind subtracts from its code.
    ///
    /// Asymmetric kinds have no fixed offset: their minimum is stored.
    pub const fn offset(self) -> i32 {
        match self {
            QuantKind::Q4_0 => 8,
            QuantKind::Q5_0 => 16,
            QuantKind::Q4_1 | QuantKind::Q5_1 | QuantKind::Q8_0 => 0,
        }
    }

    /// True when the kind stores a minimum next to the scale.
    pub const fn has_min(self) -> bool {
        matches!(self, QuantKind::Q4_1 | QuantKind::Q5_1)
    }

    /// True when the kind stores a scale and a minimum instead of a scale
    /// and a fixed offset.
    pub const fn is_asymmetric(self) -> bool {
        self.has_min()
    }

    /// The format's name, as it is written in a GGUF file.
    pub const fn name(self) -> &'static str {
        match self {
            QuantKind::Q4_0 => "Q4_0",
            QuantKind::Q4_1 => "Q4_1",
            QuantKind::Q5_0 => "Q5_0",
            QuantKind::Q5_1 => "Q5_1",
            QuantKind::Q8_0 => "Q8_0",
        }
    }
}

/// The floating-point format a decoder materialises the values in.
///
/// The destination does not change the stored bytes. It changes what a
/// decoder's arithmetic can round, and therefore how wide the certified
/// interval has to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DestFormat {
    /// Values are materialised as binary32.
    F32,
    /// Values are materialised as binary16.
    F16,
}
