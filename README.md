# fidelity-cert

**Claim (falsifiable):** the certified interval for a quantized block
contains the error that block introduces for every element — measured: 0
escapes over 100,000 blocks (3,200,000 elements) against a ground truth
computed independently of this crate. The enclosure test fails on any
escape.

**Format-step claim: FAIL.** The 0.1.1 README said the certified error of
a block never exceeded the format's own step, and that the test suite
fails otherwise. The format step is ratio `max_bound / scale > 1.00`.
The 0.1.1 harness counted a code gate at `> 1.01` and printed that count
under the format-step label. On the same 100,000-block campaign the
format-step count is 14,231 of 100,000, beside 0 of 100,000 at the
unchanged `> 1.01` code gate. All 14,231 sit in `(1.00, 1.01]`. The
largest observed block ratio is 1.004464525. The 1.01 gate was not moved.
See RESULTS.md.

Quantizing a weight tensor does not just move it: it decides, once and
for all, how far the stored value can be from the value that was
written. This crate turns that gap from a displayed number into a
*certificate*. For one quantized block it returns, for every element, an
interval that provably contains the error the block introduces, and it
can re-check that interval later against the same bytes.

- Zero external dependencies except `interval-core` (interval arithmetic
  with outward rounding). `#![forbid(unsafe_code)]`.
- `#![no_std]`, heap-free: fixed-size blocks, fixed-size certificates, no
  allocation anywhere.
- No floating-point arithmetic in the bound path. The stored binary16
  scale is expanded to an exact rational; the decoder's own rounding is
  bounded by half a unit in the last place per arithmetic step.
- SHA-256 implemented from FIPS 180-4 (public standard); unit-pinned
  vectors.
- MSRV: 1.70 (verified; see RESULTS.md).

## What is in the box

| Module | What it does |
|---|---|
| `format` | The block layouts: `Q4_0`, `Q4_1`, `Q5_0`, `Q5_1`, `Q8_0`, as public format facts; `DestFormat` for the format a decoder materialises values in |
| `block` | Encoding, parsing and reconstructing blocks; the per-element bound computation |
| `cert` | `Certificate`, `ElementBound`, `encode_block`, `certify_block`, `verify_certificate` |
| `rational` | Exact rational arithmetic on `i128` pairs, with an overflow-free comparison |
| `float` | Exact binary16 and binary32 expansion, binary16 rounding, half-ulp bounds |
| `bound` | Certified bounds as exact dyadic numbers, and their hexadecimal rendering |
| `sha256` | Streaming SHA-256 from FIPS 180-4; no heap |

## Quick start

```rust
use fidelity_cert::{encode_block, verify_certificate, DestFormat, QuantKind, Rational};

// The 32 values of one block, exactly as they were before quantization.
let values: Vec<Rational> = (0..32)
    .map(|i| Rational::from_ratio(i as i64 - 16, 8).unwrap())
    .collect();

// Encode the block and certify the error it introduces.
let encoded = encode_block(QuantKind::Q4_0, &values, DestFormat::F32).unwrap();
assert_eq!(encoded.bytes.len(), 18);

// The certificate names the block by digest and bounds every element.
for element in encoded.certificate.elements.iter() {
    // element.low and element.high are exact dyadic bounds.
    let _ = (element.low, element.high);
}

// Re-check the certificate later, against the same bytes and values.
let verified = verify_certificate(
    &encoded.certificate,
    QuantKind::Q4_0,
    encoded.bytes.as_slice(),
    &values,
    DestFormat::F32,
)
.unwrap();
assert_eq!(verified.elements_checked, 32);
```

Certifying a block that already exists — one this crate did not
produce — is the same call with the bytes you already have:

```rust
use fidelity_cert::{certify_block, DestFormat, QuantKind, Rational};

let certificate = certify_block(QuantKind::Q8_0, &block_bytes, &values, DestFormat::F32)?;
```

## The certificate

A certificate names the block it is about and states, for every
element, an interval that contains the error the block introduces:

| Field | What it is |
|---|---|
| `kind` | The format of the block |
| `block_digest` | SHA-256 of the block bytes |
| `scale_bits` | The block's binary16 scale, as stored |
| `elements` | 32 intervals, one per element: `low`, `high`, and the element index |
| `max_bound` | The largest certified bound over the block |
| `max_bound_hex` | The same bound in hexadecimal text, for logs and diffs |

`verify_certificate` re-derives every interval from the bytes and the
original values and compares. It fails on a mismatched digest, on a
single changed bound, and on a changed maximum.

## How the bound is computed

1. The scale and the minimum are read from the block as binary16 bit
   patterns and expanded to exact rationals. A binary16 value is a
   dyadic rational, so this expansion is exact: no rounding happens
   between the stored bits and the bound.
2. The value a decoder reconstructs for each code is computed exactly,
   in rational arithmetic.
3. The decoder's own arithmetic is allowed to round. Each step — the
   multiplication by the stored scale and, for the asymmetric formats,
   the addition of the stored minimum — is bounded by half a unit in the
   last place of the format the values are materialised in. That slack
   is what widens the certified interval.
4. The interval is computed with outward rounding in a scaled integer
   domain whose unit is 2^-32 of the block scale, using the interval
   arithmetic of `interval-core`.

The result is a *bound*, not a measurement: it holds for any decoder
that reads the block and rounds correctly, not only for the encoder in
this crate.

## Rounding ties

When a value falls exactly between two codes, this crate rounds to
even. That is a choice of this crate, not a promise about any other
implementation: it makes the encoder reproducible and independent of
the host's rounding mode. An implementation that breaks ties
differently produces different bytes, and the certificate for those
bytes is still exact — the certificate follows from the stored bytes,
not from the encoder's intentions.

## Evidence labels

| Label | Meaning |
|---|---|
| [measured] | Numbers produced by this crate's own test suite in this workspace; see RESULTS.md |
| [proved: path] | Read directly in a cited file of this workspace |
| [unverified] | Not checkable here |

## Clean-room note

The GGUF block layouts are public file-format facts, re-described here
in this crate's own words. The interval arithmetic is public
mathematics; the certificate format for quantization error is this
crate's design. SHA-256 is implemented from the FIPS 180-4
specification. No code was copied from any other project.

## Limitations

- **The K-quant super-block formats are not covered.** `Q4_K`, `Q5_K`,
  `Q6_K` and `Q8_K` use a different layout: a super-block of several
  sub-blocks, each with its own scale and minimum, and a set of
  per-sub-block scale factors. Certifying them needs the sub-block
  structure, not just the block layout, and is planned for 0.2. A
  certificate of this version says nothing about them.
- **One block at a time.** The certificate is per block; a tensor is a
  stream of blocks and each has to be certified on its own.
- **Exact arithmetic has a range.** Values are carried as `i128`
  rationals. A binary32 value below 2^-126 (a subnormal) needs the
  denominator 2^149, which does not fit, and is rejected with
  `CertError::Overflow` rather than approximated.
- **Ties to even is our rule**, not a guarantee about other encoders (see
  above).
- **The certificate binds bytes to bounds, not to authorship.** The
  digest detects a changed block; it says nothing about who produced
  it. Wrap the certificate externally if attestation is needed.
- **The slack assumes a correctly-rounded decoder.** A decoder that
  rounds badly, or that computes in a wider format and stores in a
  narrower one, is outside what the certificate covers.

## Layout

- `RESULTS.md` — measured counts, tightness, gates, honest limits
- `CHANGELOG.md`
- `LICENSE-MIT`, `LICENSE-APACHE`
