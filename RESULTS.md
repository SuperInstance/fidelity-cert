# RESULTS - fidelity-cert 0.1.2

The 0.1.0 and 0.1.1 trees shipped this file headed `0.1.0`. The
tightness cells below are the 0.1.0 campaign. Section "0.1.2 label
correction" records the format-step verdict.

**Date:** 2026-12-30 AKST. **Lane:** weightloom, builder subagent.
**Spec:** `weightloom/CRATE-MAP.md` C6 (fidelity-cert) plus the task brief.
Clean-room: the GGUF block layouts are public file-format facts,
re-described here in this crate's own words; SHA-256 is implemented from
FIPS 180-4; no code was copied from any other project.

## Evidence labels

| Label | Meaning |
|---|---|
| [measured] | Produced by this crate's own test suite in this workspace, on the toolchains named below |
| [proved: path] | Read directly in a cited workspace file |
| [unverified] | Not checkable here |

## The falsifiable MVP: the certificate contains the error

Acceptance shape from CRATE-MAP C6 ("0 escapes over 10^5 sampled writes,
with the bound no looser than the format's own scale factor plus
rounding"). The ground truth is computed by the test harness in
`tests/common/`, with its own exact arithmetic, its own binary16 and
binary32 expansion and its own block reader - nothing is shared with
the code under test. The harness also cross-checks that the crate and
the harness agree about every binary32 value it feeds in.

| Fixture | Blocks | Elements | Enclosure violations |
|---|---|---|---|
| All five kinds, binary32 destination | 100,000 | 3,200,000 | **0** |
| All five kinds, binary16 destination | 10,000 | 320,000 | **0** |

Inputs: uniform on plausible activation ranges (spans 1, 4, 16 and 64),
plus one adversarial block in seven that places values exactly on a
rounding tie or exactly on a representable point. The PRNG is a
fixed-seed SplitMix64, so the run is reproducible bit for bit.

The binary32 fixture carries a second check: the block is reconstructed
the way a binary32 decoder would reconstruct it, in floating point, and
the resulting error is required to be inside the certified interval as
well. That is the check that exercises the slack the certificate allows
for a decoder's rounding (0 violations). The binary16 fixture repeats
the check on the value a binary16 destination would hold.

## Tightness [measured]

Ratio = the certified upper bound divided by the true error, over the
3,200,000 elements of the binary32 fixture (elements whose true error
is exactly zero are counted separately).

| Statistic | Value |
|---|---|
| elements | 3,200,000 |
| elements with a true error of exactly zero | 57,770 |
| ratio mean | 1.000058131 |
| ratio median | 1.000002115 |
| ratio 99th percentile | 1.000599520 |
| ratio minimum | 1.000000000 |
| ratio maximum | 1.750000000 |

Block level: the largest certified bound of a block divided by that
block's own scale, over the same 100,000 blocks.

| Statistic | Value |
|---|---|
| ratio mean | 0.627999349 |
| ratio median | 0.495587151 |
| ratio maximum | 1.004464525 |
| blocks whose certified error exceeded the format step (`max_bound / scale > 1.00`) | **14,231 of 100,000** |
| blocks over the 0.1.1 code gate (`max_bound / scale > 1.01`) | **0 of 100,000** |
| blocks with ratio in `(1.00, 1.01]` | **14,231 of 100,000** |

The 0.1.1 file labelled the `> 1.01` count as "exceeded the format
step" and printed `0 of 100,000`. That label was wrong. The format
step is `> 1.00`.

The block-level median is just under one half of the block scale. The
format step is that scale, ratio `> 1.00`. The residual above the exact
error is the slack for the decoder's arithmetic (half a unit in the
last place per step) and the resolution of the scaled integer domain
the interval is computed in (2^-32 of the block scale). That slack is
why 14,231 of 100,000 blocks have `max_bound / scale > 1.00`, with
maximum 1.004464525. The ratio maximum of 1.75 comes from the
elements whose true error is near zero, where a fixed slack is
arithmetically large relative to the error; the absolute slack there is
a few units in the last place of the reconstructed value.

## What the certificate states

- The block format, the SHA-256 of the block bytes, and the block's
  binary16 scale as stored.
- For every one of the 32 elements: an exact interval containing the
  distance between the value that was written and the value a decoder
  reconstructs from the stored bytes.
- The largest of those intervals, in exact form and in hexadecimal.

`verify_certificate` re-derives every interval from the bytes and the
original values and compares: a mismatched digest, a changed bound, a
changed maximum, a changed maximum text and a mismatched kind are all
rejected, each with its own typed error.

## Design decisions [design]

- **Ties to even.** A value exactly half way between two codes is
  rounded to the even code. This is this crate's choice, not a promise
  about any other implementation; it makes the encoder reproducible and
  independent of the host's rounding mode. The rules were re-derived
  from the public description of the block layouts, not from reading
  anybody's implementation. The certificate does not depend on the
  rule: it is derived from the stored bytes, so it certifies a block
  whatever encoder produced it.
- **Encoder rules.** The block scale is derived from the block's own
  extreme values and rounded to binary16; the minimum of an asymmetric
  kind is the block's smallest value rounded to binary16; a value is
  mapped onto a code by dividing it by the *stored* scale in exact
  rational arithmetic, rounding to nearest with ties to even, and
  clamping to the code range.
- **Slack.** Each arithmetic step a decoder performs is allowed to
  round by at most half a unit in the last place of the destination
  format. The certificate states the sum of those halves.

## Gates

| Gate | Result |
|---|---|
| `cargo test` (debug, 1.99.1 stable) | 40/40 pass |
| `cargo test --release` | 40/40 pass |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo fmt --check` | clean |
| `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps` | clean |
| `cargo package` | ok - 19 files, 125.5 KiB (33.8 KiB compressed) |
| `cargo build --target thumbv6m-none-eabi` | ok (no_std, heap-free) |
| `cargo build --target thumbv7em-none-eabihf` | ok (no_std, heap-free) |

Test counts per mode: 20 unit tests in `src/`, 19 integration tests in
`tests/` (8 certificate verification, 9 byte layout, 2 MVP), and 1
doctest.

## MSRV verification

`rust-version = "1.70"`, edition 2021. The full 40-test suite was run on
the installed 1.70.0 toolchain with the lock file moved aside, so that
the dependency resolution was done by that toolchain as well [measured].

| Toolchain | Result |
|---|---|
| 1.70.0 (MSRV floor) | 40/40 pass |
| 1.99.1 (stable, default) | 40/40 pass (debug + release) |

Other installed toolchains were not exercised; the floor and the
default stable cover the claim. Cross-build checks used installed
embedded targets only (thumbv6m, thumbv7em); other cross targets
[unverified - not built].

## Name availability

`curl -s -o /dev/null -w '%{http_code}' -A 'superinstance-research-staging'
https://crates.io/api/v1/crates/fidelity-cert` -> **404** (free) at gate
time [measured: this session]. No alternate name was picked.

The one dependency, `interval-core` 0.1, is published on crates.io
[measured: the `cargo package` verification build downloaded
interval-core 0.1.1 from the registry], so the version requirement in
the manifest resolves for a publish.

## Honest limits

1. **The K-quant super-block formats are not certified.** `Q4_K`,
   `Q5_K`, `Q6_K` and `Q8_K` store a super-block of sub-blocks, each
   with its own scale and minimum, plus per-sub-block scale factors.
   Certifying them means implementing that sub-block structure - the
   d-scale and min-d encoding and the fp16 trick - and is planned for
   0.2. A 0.1.0 certificate says nothing about them.
2. **A certificate is about one block.** A tensor is a stream of
   blocks; certifying a tensor means certifying each block. There is no
   aggregate certificate yet.
3. **Exact arithmetic has a range.** Values are `i128` rationals. A
   binary32 value below 2^-126 needs the denominator 2^149, which does
   not fit; such values are rejected with `CertError::Overflow` rather
   than approximated. The same limit applies to a scale whose binary16
   pattern is subnormal on the low side.
4. **The bound assumes a correctly-rounded decoder.** It covers the
   rounding of a decoder that reads the block and evaluates it in the
   destination format (or a wider one, for the binary16 destination).
   A decoder that computes the reconstruction in a different order, or
   with a different scale, is outside what the certificate states.
5. **The binary16 scale can be coarse.** When a block's scale lands in
   the binary16 subnormal range, the stored scale itself is imprecise,
   and the values the block holds can be many steps away from it. That
   is a property of the format, and the certificate reports it rather
   than hiding it: the bound grows, it does not become wrong.
6. **The digest is integrity, not authorship.** It detects a changed
   block; it says nothing about who produced it. No signatures, keys or
   transparency log: wrap the certificate externally if attestation is
   needed.
7. **One encoder, many encoders.** The encoder in this crate is one
   encoder among the many that can produce these blocks. Its scale and
   tie rules are this crate's design. The certificate is derived from
   the bytes, so it applies to any block of these formats.
8. **Demand: 0 known users.** The question - how far does the format I
   will ship move my values - is answerable without a running engine,
   and this crate answers it exactly. That is the whole claim; no
   audience has been surveyed here.

## Files

- `src/`: `lib.rs`, `format.rs`, `block.rs`, `cert.rs`, `rational.rs`,
  `float.rs`, `bound.rs`, `sha256.rs`, `error.rs`
- `tests/`: `common/mod.rs` (independent harness), `mvp_enclosure.rs`,
  `format_layout.rs`, `certificate_verify.rs`
- `README.md`, `CHANGELOG.md`, `RESULTS.md`, `LICENSE-MIT`,
  `LICENSE-APACHE` (copied from `weightloom/crates/weight-journal/`)

## 0.1.2 label correction [measured]

Date: 2026-12-31 UTC. Source: live crates.io tarball
`fidelity-cert-0.1.1.crate`, sha256
`732f6baa42dedc960c989736105c432746f1c60a24adedbd9813d568ee319e32`,
API checksum match, HTTP 200. The certificate code is unchanged.

### Pre-registered claim

The 0.1.1 README stated: the certified error of a block never exceeded
the format's own step in any of the 100,000 blocks, largest observed
1.0045 of the block scale, threshold 0 escapes and 0 blocks over the
step, and the test suite fails otherwise.

The format step is the block's own scale. A block exceeds that step
when `max_bound / scale > 1.00`. The 0.1.1 harness counted
`max_bound / scale > 1.01` and printed that integer under the label
`blocks over the format step`. RESULTS.md line 68 then wrote
`0 of 100,000` beside a printed maximum of `1.004464525`.

The `> 1.01` gate was not moved for this release.

### Verdict

**FAIL** on the pre-registered format-step claim of 0 blocks over the
step at `> 1.00`.

Re-run of `tests/mvp_enclosure.rs`, same SplitMix64 seed
`0x5EED_F1DE_0001_0001`, same 100,000 blocks and 3,200,000 elements,
release, rustc 1.99.1:

| Count | Value |
|---|---|
| enclosure violations | 0 of 100,000 blocks / 3,200,000 elements |
| bound/true median | 1.000002115 |
| bound/true max | 1.750000000 |
| block ratio max | 1.004464525 |
| blocks over the format step (`> 1.00`) | **14,231 of 100,000** |
| blocks over the code gate (`> 1.01`) | **0 of 100,000** |
| blocks with ratio in `(1.00, 1.01]` | **14,231 of 100,000** |

All 14,231 blocks above the format step sit in `(1.00, 1.01]`. The
enclosure claim of 0 escapes is unchanged. The format-step claim is
the negative result.

The 0.1.1 sentence "the test suite fails otherwise" was not true of
the format-step count: the harness asserted the median block ratio
`<= 1.00` and did not assert a zero count at `> 1.00`. The 0.1.2
harness prints both counts with the denominator and pins the measured
pair 14,231 of 100,000 and 0 of 100,000.

### Second stdout

A landed stdout printed zero-error elements 53,847, ratio median
1.000001501, block ratio max 127.061607361, and blocks over the format
step 20,000. The landed harness re-run did not reproduce those figures.
They are **UNREPRODUCED**. This file does not substitute them for the
campaign counts above.

### What 0.1.2 does not add

The harness still compares `max_bound / scale`. It does not count
enclosure width `high - low`. `encode_block` failure still panics, and
the campaign still keeps no refusal counter.

### 0.1.2 gates [measured]

| Gate | Result |
|---|---|
| `cargo test --offline --locked` (1.99.1) | 40/40 pass |
| `cargo test --offline --locked --release` (1.99.1) | 40/40 pass |
| `cargo clippy --offline --locked --all-targets -- -D warnings` (1.99.1) | clean |
| `cargo +1.101.0 clippy --offline --locked --all-targets -- -D warnings` | clean |
| `cargo fmt --all --check` | clean |
| `cargo +1.70.0 test --offline` with `Cargo.lock` moved aside | 40/40 pass |
| `Cargo.lock` restored after the MSRV run | sha256 `c3282aa058589188e5d96bf1d6c26974ab8bf96e54f025bce107872d3f10a708` before and after |

Test counts: 20 unit tests, 19 integration tests, 1 doctest. This
write did not publish the crate.
