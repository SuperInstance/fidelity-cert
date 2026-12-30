# Changelog

All notable changes to this project will be documented in this file.

## 0.1.0 - 2026-12-30

### Added

- `format`: the GGUF quantized block layouts `Q4_0`, `Q4_1`, `Q5_0`,
  `Q5_1` and `Q8_0` as public format facts, plus `DestFormat` (binary32
  or binary16 materialisation).
- `block`: encoding, parsing and reconstructing blocks; the per-element
  error bounds, computed with exact arithmetic and outward rounding in
  a scaled integer domain whose unit is 2^-32 of the block scale.
- `cert`: `Certificate` (kind, block digest, scale, per-element bounds,
  maximum bound and its hexadecimal rendering), `encode_block`,
  `certify_block` and `verify_certificate`.
- `rational`: exact rational arithmetic on `i128` pairs, with a
  comparison that never forms a product that could overflow.
- `float`: exact binary16 and binary32 expansion from bit patterns,
  binary16 rounding to nearest with ties to even, and the half-unit-in-
  the-last-place bounds of both formats.
- `bound`: certified bounds as exact dyadic numbers, with an exact
  comparison and a fixed-capacity hexadecimal rendering.
- `sha256`: streaming SHA-256 from FIPS 180-4, no heap; pinned vectors.
- Test suite: the falsifiable MVP over 100,000 blocks (3,200,000
  elements) with an independent ground truth and a float cross-check,
  byte-layout tests for all five formats, and certificate verification
  tests (digest, bound, maximum and kind mismatches).

### Notes

- MSRV 1.70, verified on an installed toolchain (see RESULTS.md).
- Zero external dependencies except `interval-core` 0.1 (ours);
  `#![forbid(unsafe_code)]`; `no_std` and heap-free.
- The K-quant super-block formats are not covered; they are planned
  for 0.2, when the sub-block scale structure is implemented.
