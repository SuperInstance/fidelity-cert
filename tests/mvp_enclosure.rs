//! The falsifiable MVP: the certified interval must contain the true
//! error, always.
//!
//! The ground truth here is computed by the harness in `common`, with its
//! own exact arithmetic and its own block reader. The float cross-check
//! reconstructs the block the way a binary32 decoder would and checks that
//! the resulting error is inside the certified interval too, which is what
//! exercises the slack the certificate allows for a decoder's rounding.

mod common;

use std::collections::BTreeMap;

use common::{
    bound_le, bound_value, f32_to_f16_bits, parse_block, reconstruct, value_le, Rat, SplitMix64,
};
use fidelity_cert::{encode_block, DestFormat, QuantKind, Rational};

const KINDS: [QuantKind; 5] = [
    QuantKind::Q4_0,
    QuantKind::Q4_1,
    QuantKind::Q5_0,
    QuantKind::Q5_1,
    QuantKind::Q8_0,
];

/// Blocks per kind. Five kinds times this many blocks is the 100,000
/// blocks of the release gate.
const BLOCKS_PER_KIND: usize = 20_000;

/// Draw a block of values.
///
/// Most blocks are uniform on a plausible activation range; every seventh
/// block is adversarial and places values exactly on a rounding tie or
/// exactly on a representable point.
fn draw_block(rng: &mut SplitMix64, adversarial: bool) -> Vec<(Rational, Rat)> {
    let mut values = Vec::with_capacity(32);
    if adversarial {
        // A block whose scale is exactly 1.0 for the symmetric kinds, so
        // that the half-way points are known exactly.
        let anchor = match rng.next_u64() % 4 {
            0 => 8.0f32,
            1 => 16.0f32,
            2 => 127.0f32,
            _ => 15.0f32,
        };
        for index in 0..32 {
            let k = rng.next_u64() % 15;
            let choice = rng.next_u64() % 3;
            let raw = match choice {
                0 => k as f32 - 8.0 + 0.5,
                1 => k as f32 - 8.0,
                _ => (rng.next_f64() as f32 - 0.5) * 16.0,
            };
            let value = if index == 0 { anchor } else { raw };
            values.push(pair(value));
        }
    } else {
        let span = match rng.next_u64() % 4 {
            0 => 1.0f32,
            1 => 4.0f32,
            2 => 16.0f32,
            _ => 64.0f32,
        };
        for _ in 0..32 {
            let raw = (rng.next_f64() as f32 - 0.5) * 2.0 * span;
            values.push(pair(raw));
        }
    }
    values
}

/// The crate's view of a value and the harness's own exact view of it.
///
/// The two must agree: that is the cross-check that the crate expands a
/// binary32 pattern exactly.
fn pair(value: f32) -> (Rational, Rat) {
    let crate_value = Rational::from_f32_bits(value.to_bits()).unwrap();
    let harness_value = Rat::from_f32_bits(value.to_bits());
    assert_eq!(
        crate_value.num() * harness_value.den,
        harness_value.num * crate_value.den(),
        "the crate and the harness disagree about a binary32 value"
    );
    (crate_value, harness_value)
}

/// The float reconstruction a binary32 decoder would compute.
fn float_reconstruction(kind: QuantKind, parsed: &common::Parsed, index: usize) -> f64 {
    let code = parsed.codes[index] as f32;
    let scale = parsed.scale.to_f64() as f32;
    let min = parsed.min.to_f64() as f32;
    match kind {
        QuantKind::Q4_0 | QuantKind::Q5_0 | QuantKind::Q8_0 => {
            ((code - kind.offset() as f32) * scale) as f64
        }
        QuantKind::Q4_1 | QuantKind::Q5_1 => ((code * scale) + min) as f64,
    }
}

#[test]
fn certified_interval_contains_the_true_error() {
    let mut rng = SplitMix64::new(0x5EED_F1DE_0001_0001);
    let mut violations: Vec<String> = Vec::new();
    let mut elements = 0u64;
    let mut blocks = 0u64;
    let mut ratios: Vec<f64> = Vec::new();
    let mut zero_error_elements = 0u64;
    let mut per_kind: BTreeMap<&'static str, (u64, u64)> = BTreeMap::new();
    let mut block_ratios: Vec<f64> = Vec::new();

    for kind in KINDS {
        for block_index in 0..BLOCKS_PER_KIND {
            let adversarial = block_index % 7 == 0;
            let drawn = draw_block(&mut rng, adversarial);
            let values: Vec<Rational> = drawn.iter().map(|(c, _)| *c).collect();
            let encoded = encode_block(kind, &values, DestFormat::F32).unwrap_or_else(|e| {
                panic!("{kind:?} block {block_index} failed: {e:?}; values: {values:?}")
            });
            let parsed = parse_block(kind, encoded.bytes.as_slice());

            for (index, (_, value)) in drawn.iter().enumerate() {
                elements += 1;
                let exact = reconstruct(kind, &parsed, index);
                let truth = Rat::abs_diff(*value, exact);
                let high = bound_value(&encoded.certificate.elements[index].high);

                if !bound_le(&encoded.certificate.elements[index].low, truth) {
                    violations.push(format!(
                        "{:?} block {} element {}: {} below the certified low bound",
                        kind,
                        block_index,
                        index,
                        truth.to_f64()
                    ));
                }
                if !value_le(&encoded.certificate.elements[index].high, truth) {
                    violations.push(format!(
                        "{:?} block {} element {}: {} above the certified high bound",
                        kind,
                        block_index,
                        index,
                        truth.to_f64()
                    ));
                }
                // The float cross-check: what a binary32 decoder would see.
                let float_error =
                    (value.to_f64() - float_reconstruction(kind, &parsed, index)).abs();
                if float_error > high.to_f64() {
                    violations.push(format!(
                        "{:?} block {} element {}: float error {} above the certified high bound {}",
                        kind, block_index, index, float_error, high.to_f64()
                    ));
                }

                let true_error = truth.to_f64();
                if true_error > 0.0 {
                    ratios.push(high.to_f64() / true_error);
                } else {
                    zero_error_elements += 1;
                }
            }
            // How the certified maximum compares with the format's own
            // scale: the block's largest certified error against the
            // block's step.
            let scale = parsed.scale.to_f64();
            if scale > 0.0 {
                let ratio = bound_value(&encoded.certificate.max_bound).to_f64() / scale;
                block_ratios.push(ratio);
            }
            blocks += 1;
        }
        let entry = per_kind.entry(kind.name()).or_insert((0, 0));
        entry.0 += 1;
    }

    assert!(
        violations.is_empty(),
        "{} enclosure violations; first: {}",
        violations.len(),
        violations.first().cloned().unwrap_or_default()
    );
    assert_eq!(blocks, 100_000);
    assert_eq!(elements, 3_200_000);

    ratios.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mean = ratios.iter().sum::<f64>() / ratios.len() as f64;
    let median = ratios[ratios.len() / 2];
    let p99 = ratios[(ratios.len() as f64 * 0.99) as usize];
    let max = *ratios.last().unwrap();
    let min = *ratios.first().unwrap();
    println!("blocks {}", blocks);
    println!("elements {}", elements);
    println!("zero-error elements {}", zero_error_elements);
    println!("ratio mean {:.9}", mean);
    println!("ratio median {:.9}", median);
    println!("ratio p99 {:.9}", p99);
    println!("ratio min {:.9}", min);
    println!("ratio max {:.9}", max);
    block_ratios.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let block_mean = block_ratios.iter().sum::<f64>() / block_ratios.len() as f64;
    let block_median = block_ratios[block_ratios.len() / 2];
    let block_max = *block_ratios.last().unwrap();
    println!("block ratio mean {:.9}", block_mean);
    println!("block ratio median {:.9}", block_median);
    println!("block ratio max {:.9}", block_max);
    println!("per-kind blocks {:?}", per_kind);
    // Format step is ratio > 1.00: max_bound strictly above the block's
    // own scale. The 0.1.1 harness counted a separate code gate at
    // ratio > 1.01 and printed that count under the format-step label.
    // Both counts are printed with the block denominator. The 1.01 gate
    // is left where 0.1.1 put it; it is not moved to force a result.
    let over_format_step = block_ratios.iter().filter(|r| **r > 1.00).count();
    let over_code_gate = block_ratios.iter().filter(|r| **r > 1.01).count();
    let in_gap = block_ratios
        .iter()
        .filter(|r| **r > 1.00 && **r <= 1.01)
        .count();
    println!(
        "blocks over the format step (>1.00) {} of {}",
        over_format_step,
        block_ratios.len()
    );
    println!(
        "blocks over the code gate (>1.01) {} of {}",
        over_code_gate,
        block_ratios.len()
    );
    println!(
        "blocks with ratio in (1.00, 1.01] {} of {}",
        in_gap,
        block_ratios.len()
    );
    assert_eq!(block_ratios.len(), 100_000);
    // Pinned to the 0.1.2 re-run of this campaign. The format-step claim
    // of 0 blocks at > 1.00 is a FAIL at 14,231 of 100,000. The > 1.01
    // code gate is unchanged and stays at 0 of 100,000.
    assert_eq!(over_format_step, 14_231);
    assert_eq!(over_code_gate, 0);
    assert_eq!(in_gap, 14_231);
    assert!(
        block_median <= 1.0,
        "the median block ratio {block_median} exceeds the format step"
    );
}

#[test]
fn binary16_destination_is_also_enclosed() {
    let mut rng = SplitMix64::new(0x16D0_0001_0000_0001);
    let mut violations = 0u64;
    let mut elements = 0u64;
    for kind in KINDS {
        for block_index in 0..2000 {
            let drawn = draw_block(&mut rng, block_index % 5 == 0);
            let values: Vec<Rational> = drawn.iter().map(|(c, _)| *c).collect();
            let encoded = encode_block(kind, &values, DestFormat::F16).unwrap();
            let parsed = parse_block(kind, encoded.bytes.as_slice());
            for (index, (_, value)) in drawn.iter().enumerate() {
                elements += 1;
                let exact = reconstruct(kind, &parsed, index);
                let truth = Rat::abs_diff(*value, exact);
                let high = bound_value(&encoded.certificate.elements[index].high);
                let float_value = float_reconstruction(kind, &parsed, index) as f32;
                let narrowed = f32_to_f16_bits(float_value);
                let narrowed_value = Rat::from_f16_bits(narrowed);
                let narrowed_error = Rat::abs_diff(*value, narrowed_value);
                if !bound_le(&encoded.certificate.elements[index].low, truth)
                    || !value_le(&encoded.certificate.elements[index].high, truth)
                    || !value_le(&encoded.certificate.elements[index].high, narrowed_error)
                {
                    violations += 1;
                }
                let _ = high;
            }
        }
    }
    assert_eq!(violations, 0, "binary16 destination violations");
    assert_eq!(elements, 320_000);
}
