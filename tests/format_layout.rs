//! The stored byte layout, checked against the public format facts.

use fidelity_cert::block::{self, BlockParams};
use fidelity_cert::{encode_block, DestFormat, QuantKind, Rational, BLOCK_VALUES};

fn params(scale: u16, min: u16, codes: [i32; 32]) -> BlockParams {
    BlockParams {
        scale_bits: scale,
        min_bits: min,
        codes,
    }
}

#[test]
fn block_lengths_match_the_format() {
    assert_eq!(QuantKind::Q4_0.block_len(), 18);
    assert_eq!(QuantKind::Q4_1.block_len(), 20);
    assert_eq!(QuantKind::Q5_0.block_len(), 22);
    assert_eq!(QuantKind::Q5_1.block_len(), 24);
    assert_eq!(QuantKind::Q8_0.block_len(), 34);
    assert_eq!(BLOCK_VALUES, 32);
}

#[test]
fn q4_0_is_a_scale_then_packed_nibbles() {
    let mut codes = [0i32; 32];
    for (index, slot) in codes.iter_mut().enumerate() {
        *slot = (index % 16) as i32;
    }
    let bytes = block::serialize(QuantKind::Q4_0, &params(0x3c00, 0, codes));
    assert_eq!(bytes.len(), 18);
    assert_eq!(&bytes.as_slice()[0..2], &[0x00, 0x3c]);
    for pair in 0..16 {
        let expected = (codes[2 * pair] as u8) | ((codes[2 * pair + 1] as u8) << 4);
        assert_eq!(bytes.as_slice()[2 + pair], expected);
    }
    // The low nibble of a byte holds the even value.
    assert_eq!(bytes.as_slice()[2] & 0x0f, 0);
    assert_eq!(bytes.as_slice()[2] >> 4, 1);
}

#[test]
fn q4_1_is_a_scale_then_a_minimum_then_packed_nibbles() {
    let mut codes = [0i32; 32];
    for (index, slot) in codes.iter_mut().enumerate() {
        *slot = (index % 16) as i32;
    }
    let bytes = block::serialize(QuantKind::Q4_1, &params(0x3c00, 0xbc00, codes));
    assert_eq!(bytes.len(), 20);
    assert_eq!(&bytes.as_slice()[0..2], &[0x00, 0x3c]);
    assert_eq!(&bytes.as_slice()[2..4], &[0x00, 0xbc]);
    for pair in 0..16 {
        let expected = (codes[2 * pair] as u8) | ((codes[2 * pair + 1] as u8) << 4);
        assert_eq!(bytes.as_slice()[4 + pair], expected);
    }
}

#[test]
fn q5_0_is_a_scale_then_a_bit_plane_then_packed_nibbles() {
    let mut codes = [0i32; 32];
    for (index, slot) in codes.iter_mut().enumerate() {
        *slot = index as i32;
    }
    let bytes = block::serialize(QuantKind::Q5_0, &params(0x3c00, 0, codes));
    assert_eq!(bytes.len(), 22);
    assert_eq!(&bytes.as_slice()[0..2], &[0x00, 0x3c]);
    let mut plane = 0u32;
    for (index, code) in codes.iter().enumerate() {
        if code & 0x10 != 0 {
            plane |= 1 << index;
        }
    }
    assert_eq!(&bytes.as_slice()[2..6], &plane.to_le_bytes());
    for pair in 0..16 {
        let expected = (codes[2 * pair] & 0x0f) as u8 | ((codes[2 * pair + 1] & 0x0f) as u8) << 4;
        assert_eq!(bytes.as_slice()[6 + pair], expected);
    }
}

#[test]
fn q5_1_is_a_scale_then_a_minimum_then_a_bit_plane_then_packed_nibbles() {
    let mut codes = [0i32; 32];
    for (index, slot) in codes.iter_mut().enumerate() {
        *slot = index as i32;
    }
    let bytes = block::serialize(QuantKind::Q5_1, &params(0x3c00, 0xbc00, codes));
    assert_eq!(bytes.len(), 24);
    assert_eq!(&bytes.as_slice()[0..2], &[0x00, 0x3c]);
    assert_eq!(&bytes.as_slice()[2..4], &[0x00, 0xbc]);
    let mut plane = 0u32;
    for (index, code) in codes.iter().enumerate() {
        if code & 0x10 != 0 {
            plane |= 1 << index;
        }
    }
    assert_eq!(&bytes.as_slice()[4..8], &plane.to_le_bytes());
}

#[test]
fn q8_0_is_a_scale_then_signed_codes() {
    let mut codes = [0i32; 32];
    for (index, slot) in codes.iter_mut().enumerate() {
        *slot = index as i32 - 16;
    }
    let bytes = block::serialize(QuantKind::Q8_0, &params(0x3c00, 0, codes));
    assert_eq!(bytes.len(), 34);
    assert_eq!(&bytes.as_slice()[0..2], &[0x00, 0x3c]);
    for (index, code) in codes.iter().enumerate() {
        assert_eq!(bytes.as_slice()[2 + index], *code as i8 as u8);
    }
}

#[test]
fn a_uniform_block_of_one_carries_a_scale_of_one_eighth() {
    let values: Vec<Rational> = (0..32)
        .map(|_| Rational::from_ratio(1, 1).unwrap())
        .collect();
    let encoded = encode_block(QuantKind::Q4_0, &values, DestFormat::F32).unwrap();
    // The scale is 1/8 = 2^-3, so the binary16 exponent field is 12.
    assert_eq!(encoded.bytes.as_slice()[0..2], [0x00, 0x30]);
    // The value 1.0 is eight steps above the offset, so it saturates at
    // the largest code: the format covers -8..=7 steps.
    let params = block::parse(QuantKind::Q4_0, encoded.bytes.as_slice()).unwrap();
    assert_eq!(params.codes[0], 15);
}

#[test]
fn every_block_round_trips_through_its_bytes() {
    for kind in [
        QuantKind::Q4_0,
        QuantKind::Q4_1,
        QuantKind::Q5_0,
        QuantKind::Q5_1,
        QuantKind::Q8_0,
    ] {
        let values: Vec<Rational> = (0..32)
            .map(|i| Rational::from_ratio(i as i64 - 13, 3).unwrap())
            .collect();
        let encoded = encode_block(kind, &values, DestFormat::F32).unwrap();
        let parsed = block::parse(kind, encoded.bytes.as_slice()).unwrap();
        for code in parsed.codes.iter() {
            assert!(*code >= kind.code_min() && *code <= kind.code_max());
        }
        let reserialised = block::serialize(kind, &parsed);
        assert_eq!(reserialised.as_slice(), encoded.bytes.as_slice());
    }
}

#[test]
fn parsing_rejects_a_wrong_length() {
    let values: Vec<Rational> = (0..32)
        .map(|_| Rational::from_ratio(1, 1).unwrap())
        .collect();
    let encoded = encode_block(QuantKind::Q4_0, &values, DestFormat::F32).unwrap();
    let short = &encoded.bytes.as_slice()[..17];
    assert!(block::parse(QuantKind::Q4_0, short).is_err());
}
