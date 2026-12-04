//! Bounded exhaustive checks via `formalmethods::proof` (replaces the former
//! `src/proofs.rs` / `cargo kani` suite). Keep leaf domains ≤ `CI_LEAF_PATH_SOFT_LIMIT`
//! so `ProofVerdict::Verified` finishes in CI.

use anyrepair::audio::Mp3Validator;
use anyrepair::binary_detection::detect_binary_format;
use anyrepair::binary_traits::BinaryValidator;
use formalmethods::{ProofVerdict, proof};

/// Four-corner byte alphabet — 4^6 = 4096 leaf paths (panic-freedom harnesses).
const BYTE_ALPHA: &[u8] = &[0, 0xFF, 0x89, 0x50];

/// Two-symbol alphabet — 2^12 = 4096 paths for 12-byte detection soundness (P1).
const BIN2: &[u8] = &[0x00, 0xFF];

fn assert_detection_soundness(data: &[u8]) {
    if let Some(r) = detect_binary_format(data) {
        let is_riff = data.len() >= 4 && data[0..4] == *b"RIFF";
        match (r.format, r.confidence) {
            ("png", c) if c >= 0.99 => proof::assert(
                data.len() >= 8
                    && data[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
                "png@0.99 implies full PNG signature",
            ),
            ("jpeg", c) if c >= 0.95 => {
                proof::assert(data.len() >= 2 && data[0..2] == [0xFF, 0xD8], "jpeg@0.95 implies SOI")
            }
            ("wav", c) if c >= 0.95 => proof::assert(
                data.len() >= 12 && is_riff && data[8..12] == *b"WAVE",
                "wav@0.95 implies RIFF....WAVE",
            ),
            ("webp", c) if c >= 0.95 => proof::assert(
                data.len() >= 12 && is_riff && data[8..12] == *b"WEBP",
                "webp@0.95 implies RIFF....WEBP",
            ),
            ("webp", c) if c >= 0.8 => proof::assert(
                data.len() >= 12 && is_riff && data[8..12].eq_ignore_ascii_case(b"WEBP"),
                "webp@0.8 implies case-variant WEBP tag",
            ),
            ("flac", c) if c >= 0.95 => {
                proof::assert(data.len() >= 4 && data[0..4] == *b"fLaC", "flac@0.95 implies fLaC")
            }
            ("mp3", c) if c >= 0.9 => proof::assert(
                data.len() >= 3 && data[0..3] == *b"ID3",
                "mp3@0.9 implies ID3",
            ),
            ("mp4", c) if c >= 0.95 => proof::assert(
                data.len() >= 12
                    && data[4..8] == *b"ftyp"
                    && (data[8..12] == *b"isom"
                        || data[8..12] == *b"mp41"
                        || data[8..12] == *b"mp42"
                        || data[8..12] == *b"avc1"
                        || data[8..12] == *b"dash"),
                "mp4@0.95 implies ftyp with a known MP4 brand",
            ),
            ("mov", c) if c >= 0.95 => proof::assert(
                data.len() >= 12
                    && data[4..8] == *b"ftyp"
                    && (data[8..12] == *b"qt  " || data[8..12] == *b"qt20"),
                "mov@0.95 implies ftyp with a QuickTime brand",
            ),
            _ => {}
        }
    }
}

#[test]
fn proof_detect_never_panics_on_bounded_short_inputs() {
    let opts = proof::opts_for_sym_bytes(BYTE_ALPHA.len(), 6, 1);
    assert!(proof::domain_within_ci_limit(
        proof::sym_bytes_domain(BYTE_ALPHA.len(), 6),
    ));
    let r = proof::verify_with(&opts, || {
        let buf = proof::sym_bytes_fixed::<6>(BYTE_ALPHA);
        let len = proof::any_of(&[0usize, 1, 2, 3, 4, 5, 6]);
        let _ = detect_binary_format(&buf[..len]);
    });
    assert_eq!(r.verdict, ProofVerdict::Verified);
}

#[test]
fn proof_mp3_validator_never_panics_on_bounded_inputs() {
    let opts = proof::opts_for_sym_bytes(BYTE_ALPHA.len(), 6, 1);
    let r = proof::verify_with(&opts, || {
        let buf = proof::sym_bytes_fixed::<6>(BYTE_ALPHA);
        let _ = Mp3Validator.is_valid(&buf);
    });
    assert_eq!(r.verdict, ProofVerdict::Verified);
}

#[test]
fn proof_detection_soundness_high_confidence_magic_bytes() {
    let opts = proof::opts_for_sym_bytes(BIN2.len(), 12, 1);
    assert!(proof::domain_within_ci_limit(proof::sym_bytes_domain(BIN2.len(), 12)));
    let r = proof::verify_with(&opts, || {
        let buf = proof::sym_bytes_fixed::<12>(BIN2);
        assert_detection_soundness(&buf);
    });
    assert_eq!(r.verdict, ProofVerdict::Verified);
}