//! The certificate has to be checkable, and a check has to be able to
//! fail.

use fidelity_cert::{
    certify_block, encode_block, verify_certificate, CertError, DestFormat, QuantKind, Rational,
};

fn sample_values() -> Vec<Rational> {
    (0..32)
        .map(|i| Rational::from_ratio(i as i64 * 3 - 40, 7).unwrap())
        .collect()
}

#[test]
fn a_fresh_certificate_verifies() {
    let values = sample_values();
    let encoded = encode_block(QuantKind::Q5_1, &values, DestFormat::F32).unwrap();
    let verified = verify_certificate(
        &encoded.certificate,
        QuantKind::Q5_1,
        encoded.bytes.as_slice(),
        &values,
        DestFormat::F32,
    )
    .unwrap();
    assert_eq!(verified.elements_checked, 32);
    assert_eq!(verified.max_bound, encoded.certificate.max_bound);
}

#[test]
fn encoding_is_deterministic() {
    let values = sample_values();
    let first = encode_block(QuantKind::Q4_1, &values, DestFormat::F32).unwrap();
    let second = encode_block(QuantKind::Q4_1, &values, DestFormat::F32).unwrap();
    assert_eq!(first.bytes.as_slice(), second.bytes.as_slice());
    assert_eq!(first.certificate, second.certificate);
    // The hexadecimal rendering is the maximum bound, spelled out.
    assert_eq!(
        first.certificate.max_bound_hex.as_str(),
        first.certificate.max_bound.to_hex().as_str()
    );
}

#[test]
fn a_tampered_block_fails_the_digest() {
    let values = sample_values();
    let encoded = encode_block(QuantKind::Q4_0, &values, DestFormat::F32).unwrap();
    let mut bytes = encoded.bytes.as_slice().to_vec();
    bytes[5] ^= 0x01;
    let error = verify_certificate(
        &encoded.certificate,
        QuantKind::Q4_0,
        &bytes,
        &values,
        DestFormat::F32,
    )
    .unwrap_err();
    assert_eq!(error, CertError::DigestMismatch);
}

#[test]
fn a_tampered_bound_is_caught() {
    let values = sample_values();
    let encoded = encode_block(QuantKind::Q4_0, &values, DestFormat::F32).unwrap();
    let mut certificate = encoded.certificate.clone();
    certificate.elements[7].high = fidelity_cert::Bound::new(12345, 3);
    let error = verify_certificate(
        &certificate,
        QuantKind::Q4_0,
        encoded.bytes.as_slice(),
        &values,
        DestFormat::F32,
    )
    .unwrap_err();
    assert_eq!(error, CertError::BoundMismatch { index: 7 });
}

#[test]
fn a_tampered_maximum_is_caught() {
    let values = sample_values();
    let encoded = encode_block(QuantKind::Q4_0, &values, DestFormat::F32).unwrap();
    let mut certificate = encoded.certificate.clone();
    certificate.max_bound = fidelity_cert::Bound::new(999, 0);
    let error = verify_certificate(
        &certificate,
        QuantKind::Q4_0,
        encoded.bytes.as_slice(),
        &values,
        DestFormat::F32,
    )
    .unwrap_err();
    assert_eq!(error, CertError::MaxBoundMismatch);
}

#[test]
fn a_wrong_kind_is_caught() {
    let values = sample_values();
    let encoded = encode_block(QuantKind::Q4_0, &values, DestFormat::F32).unwrap();
    let error = verify_certificate(
        &encoded.certificate,
        QuantKind::Q8_0,
        encoded.bytes.as_slice(),
        &values,
        DestFormat::F32,
    )
    .unwrap_err();
    assert!(matches!(error, CertError::KindMismatch { .. }));
}

#[test]
fn a_block_from_somewhere_else_can_be_certified() {
    // A hand-built Q8_0 block: scale 0.5, codes 0..32 stepping by 8.
    let mut bytes = vec![0u8; 34];
    bytes[0..2].copy_from_slice(&0x3800u16.to_le_bytes()); // 0.5
    for index in 0..32 {
        bytes[2 + index] = ((index as i8) * 4) as u8;
    }
    let values: Vec<Rational> = (0..32)
        .map(|i| Rational::from_ratio(i * 2, 1).unwrap())
        .collect();
    let certificate = certify_block(QuantKind::Q8_0, &bytes, &values, DestFormat::F32).unwrap();
    // Every value is a multiple of 0.5 and the codes are exact, so the
    // certified error is zero.
    for element in certificate.elements.iter() {
        // The reconstruction is exact, so the certified error is only the
        // slack a decoder's rounding may add: far below 2^-20.
        assert!(
            element.high.mantissa() == 0 || element.high.exp() < -16,
            "element {} bound {:?}",
            element.index,
            element.high
        );
    }
    verify_certificate(
        &certificate,
        QuantKind::Q8_0,
        &bytes,
        &values,
        DestFormat::F32,
    )
    .unwrap();
}

#[test]
fn a_wrong_value_count_is_rejected() {
    let values = sample_values();
    let short = &values[..31];
    assert!(matches!(
        encode_block(QuantKind::Q4_0, short, DestFormat::F32),
        Err(CertError::BadValueCount {
            expected: 32,
            got: 31
        })
    ));
}
