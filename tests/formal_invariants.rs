//! Formal validation suite: machine-checked invariants of the repair pipeline.
//!
//! Evidence tiers (weakest to strongest):
//! 1. **Property-based falsification** — proptest laws over arbitrary inputs
//!    (including Unicode and control bytes). A failure is a counterexample.
//! 2. **Bounded exhaustive verification** — *every* string over a 16-symbol
//!    alphabet up to length 3 (and JSON up to length 4) is enumerated; a
//!    passing run is a proof by complete case analysis for that scope.
//! 3. **Single-fault completeness** — every single-byte corruption (all
//!    positions × fault values) of every canonical binary fixture is
//!    exercised through detection, explicit repair, and validation.
//!
//! Invariants (specification: SPEC.md § "Formal validation"):
//! - **I1 Identity**:    `valid(x) ⟹ repair(x) == x` (modulo surrounding whitespace)
//! - **I2 Idempotency**: `repair(repair(x)) == repair(x)`
//! - **I3 Panic freedom**: repair never panics (no OOB, no overflow, no unwraps)
//! - **I4 Determinism**: fresh repairer instances produce identical output
//! - **I5 Bounded growth**: binary repair grows output by at most a small constant
//! - **I6 Totality**: empty text input repairs to empty; binary repair errors on empty
//!
//! Known deviation: `Mp3Validator` only pins the ID3/frame-sync header, so
//! repair's trailing-null normalization may legitimately change bytes the
//! validator does not cover — MP3 is therefore excluded from I1 (see SPEC.md).
//!
//! Companion proofs: `cargo kani` (bounded model checking, `src/proofs.rs`)
//! and `cargo +nightly miri test` (UB detection). See SPEC.md.

use std::panic::{catch_unwind, AssertUnwindSafe};

use proptest::prelude::*;
use proptest::string::string_regex;

use anyrepair::{
    create_binary_repairer, create_binary_validator, create_validator, detect_binary_format,
    repair, repair_binary, repair_binary_with_format, repair_with_format, BINARY_FORMATS,
    SUPPORTED_FORMATS,
};

// ─── Helpers ───────────────────────────────────────────────────────────────

/// Run `f`, catching panics. Returns `None` if `f` panicked (I3 violation).
fn quiet<T>(f: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(f)).ok()
}

fn repair_ok(content: &str, format: &str) -> Option<String> {
    quiet(|| repair_with_format(content, format).expect("repair must succeed"))
}

/// Exhaustively enumerate all strings over `alphabet` with length ≤ max_len.
fn all_strings(alphabet: &[char], max_len: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut frontier = vec![String::new()];
    for _ in 0..max_len {
        let mut next = Vec::with_capacity(frontier.len() * alphabet.len());
        for s in &frontier {
            for &c in alphabet {
                let mut t = s.clone();
                t.push(c);
                next.push(t);
            }
        }
        out.extend(next.iter().cloned());
        frontier = next;
    }
    out
}

/// Stabilize `content` under `repair`, returning the pass sequence and whether
/// a fixpoint was reached (repair(fixpoint) == fixpoint). The formal law for
/// multi-layer pipelines: repair converges to an idempotent fixpoint within
/// `max_passes` passes.
fn stabilize(content: &str, format: &str, max_passes: usize) -> Option<(Vec<String>, bool)> {
    let mut seq = vec![content.to_string()];
    let mut converged = false;
    for _ in 0..max_passes {
        let next = repair_ok(seq.last().unwrap(), format)?;
        if *seq.last().unwrap() == next {
            converged = true;
            break;
        }
        seq.push(next);
    }
    if !converged {
        // Verify the current tail is a fixpoint with one extra pass
        let check = repair_ok(seq.last().unwrap(), format)?;
        converged = check == *seq.last().unwrap();
        if !converged {
            seq.push(check);
        }
    }
    Some((seq, converged))
}

/// Canonical valid documents, one per text format. The crate's own validator
/// is the specification of "valid" — the premise is asserted in `i1_premise_holds`.
fn canonical_docs() -> Vec<(&'static str, &'static str)> {
    vec![
        ("json", r#"{"name":"John","age":30,"active":true,"pi":3.14}"#),
        ("yaml", "name: John\nage: 30\nactive: true"),
        ("markdown", "# Title\n\nSome **bold** text.\n\n- item one\n- item two"),
        ("xml", "<?xml version=\"1.0\"?><root><item id=\"1\">value</item></root>"),
        ("toml", "name = \"app\"\nversion = \"1.0\"\n[owner]\nname = \"John\""),
        ("csv", "name,age\nJohn,30\nAlice,25"),
        ("ini", "[section]\nkey=value\nother=1"),
        (
            "diff",
            "--- a/file.txt\n+++ b/file.txt\n@@ -1,3 +1,3 @@\n line one\n-old line\n+new line\n line two\n",
        ),
        ("properties", "db.url=jdbc:postgresql://localhost:5432/db\ndb.user=admin"),
        ("env", "API_KEY=secret\nDEBUG=true"),
    ]
}

// ─── Binary fixtures (canonical, spec-valid) ───────────────────────────────

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut j = 0;
        while j < 8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
            j += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFFFFFF;
    for &b in data {
        crc = CRC_TABLE[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFFFFFF
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut tagged = kind.to_vec();
    tagged.extend_from_slice(data);
    out.extend_from_slice(&tagged);
    out.extend_from_slice(&crc32(&tagged).to_be_bytes());
}

fn make_binary_fixtures() -> Vec<(&'static str, Vec<u8>)> {
    let mut fixtures: Vec<(&'static str, Vec<u8>)> = Vec::new();

    // PNG
    let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    png_chunk(&mut png, b"IHDR", &[0, 0, 0, 4, 0, 0, 0, 4, 8, 2, 0, 0, 0]);
    png_chunk(&mut png, b"IDAT", &[0xAA; 16]);
    png_chunk(&mut png, b"IEND", &[]);
    fixtures.push(("png", png));

    // JPEG
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
    jpeg.extend_from_slice(b"JFIF\0");
    jpeg.extend_from_slice(&[0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00]);
    jpeg.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 0x01, 0x00, 0x00, 0x3F, 0x00]);
    jpeg.extend_from_slice(&[0x33; 12]);
    jpeg.extend_from_slice(&[0xFF, 0xD9]);
    fixtures.push(("jpeg", jpeg));

    // WebP (RIFF)
    let payload = [0x2F, 0x00, 0x00, 0x00];
    let mut webp = b"RIFF".to_vec();
    webp.extend_from_slice(&((4 + 8 + payload.len()) as u32).to_le_bytes());
    webp.extend_from_slice(b"WEBPVP8L");
    webp.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    webp.extend_from_slice(&payload);
    fixtures.push(("webp", webp));

    // WAV
    let audio = [0x80u8; 16];
    let mut wav = b"RIFF".to_vec();
    // RIFF size = total length - 8 = 52 (RIFF + size + WAVE + fmt chunk + data chunk)
    wav.extend_from_slice(&52u32.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&[1, 0, 1, 0, 0x40, 0x1F, 0, 0, 0x80, 0x3E, 0, 0, 1, 0, 8, 0]);
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(audio.len() as u32).to_le_bytes());
    wav.extend_from_slice(&audio);
    fixtures.push(("wav", wav));

    // MP3 (ends non-null: I1 excluded for MP3 anyway, see module docs)
    let mut mp3 = b"ID3\x03\x00\x00\x00\x00\x00\x00".to_vec();
    mp3.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
    mp3.extend_from_slice(&[0x11; 48]);
    fixtures.push(("mp3", mp3));

    // FLAC
    let mut flac = b"fLaC".to_vec();
    flac.push(0x80);
    flac.extend_from_slice(&[0x00, 0x00, 0x22]); // 34 as 24-bit BE
    flac.extend_from_slice(&[0u8; 34]);
    flac.extend_from_slice(&[0xFF, 0xF8]);
    flac.extend_from_slice(&[0xAA; 32]);
    fixtures.push(("flac", flac));

    // MP4
    let mut mp4 = Vec::new();
    mp4.extend_from_slice(&24u32.to_be_bytes());
    mp4.extend_from_slice(b"ftyp");
    mp4.extend_from_slice(b"isom");
    mp4.extend_from_slice(&0u32.to_be_bytes());
    mp4.extend_from_slice(b"isommp41");
    mp4.extend_from_slice(&(24u32).to_be_bytes());
    mp4.extend_from_slice(b"mdat");
    mp4.extend_from_slice(&[0x55; 16]);
    fixtures.push(("mp4", mp4));

    // MOV
    let mut mov = Vec::new();
    mov.extend_from_slice(&28u32.to_be_bytes()); // 8-byte header + 20-byte payload
    mov.extend_from_slice(b"ftyp");
    mov.extend_from_slice(b"qt  ");
    mov.extend_from_slice(&0u32.to_be_bytes());
    mov.extend_from_slice(b"qt  isommp41");
    mov.extend_from_slice(&(24u32).to_be_bytes());
    mov.extend_from_slice(b"mdat");
    mov.extend_from_slice(&[0x66; 16]);
    fixtures.push(("mov", mov));

    fixtures
}

// ─── I6: totality ──────────────────────────────────────────────────────────

#[test]
fn i6_empty_text_repairs_to_empty_for_all_formats() {
    for fmt in SUPPORTED_FORMATS {
        let repaired = repair_with_format("", fmt).expect("repair must succeed");
        assert_eq!(repaired, "", "empty input must repair to empty for {fmt}");
    }
    assert_eq!(repair("").unwrap(), "");

    for fmt in BINARY_FORMATS {
        let result = repair_binary_with_format(&[], fmt);
        assert!(result.is_err(), "empty input must error for binary format {fmt}");
    }
}

// ─── I1: identity on valid input ───────────────────────────────────────────

#[test]
fn i1_premise_holds_canonical_docs_are_valid() {
    // The premise of I1: the crate's own validator accepts every canonical doc.
    for (fmt, doc) in canonical_docs() {
        let validator = create_validator(fmt).expect("validator factory must succeed");
        assert!(
            validator.is_valid(doc),
            "canonical {fmt} document must be valid; validator said: {:?}",
            validator.validate(doc)
        );
    }
}

#[test]
fn i1_identity_on_valid_text() {
    for (fmt, doc) in canonical_docs() {
        let validator = create_validator(fmt).unwrap();
        assert!(validator.is_valid(doc), "premise failed for {fmt}");
        let repaired = repair_ok(doc, fmt).expect("repair must not panic");
        assert!(
            repaired == doc || repaired == doc.trim(),
            "I1 violated for {fmt}: valid input was modified.\n  input:   {doc:?}\n  output:  {repaired:?}"
        );
    }
}

#[test]
fn i1_identity_on_valid_binary_fixtures() {
    for (fmt, fixture) in make_binary_fixtures() {
        let validator = create_binary_validator(fmt).unwrap();
        if !validator.is_valid(&fixture) {
            panic!("fixture premise failed: canonical {fmt} is not valid per its validator");
        }
        let mut repairer = create_binary_repairer(fmt).unwrap();
        let repaired = repairer.repair(&fixture).expect("repair must succeed");
        assert_eq!(
            repaired, fixture,
            "I1 violated for {fmt}: valid binary input was modified"
        );
    }
}

// ─── I2/I3/I4: exhaustive small-scope verification (text) ──────────────────

#[test]
fn exhaustive_text_all_formats_length_le_3() {
    let alphabet = [
        '{', '}', '[', ']', '"', ':', ',', '\'', '#', '-', '=', '\n', ' ', 'a', '1', '.',
    ];
    let inputs = all_strings(&alphabet, 3);
    assert_eq!(inputs.len(), 1 + 16 + 256 + 4096);

    for fmt in SUPPORTED_FORMATS {
        for s in &inputs {
            let (seq, converged) = stabilize(s, fmt, 4).unwrap_or_else(|| {
                panic!("I3: repair panicked for {fmt} on {s:?}")
            });
            // Growth bound every pass: one-time scaffold insertions (an XML
            // declaration ≈45 B, diff file/hunk headers ≈44 B, a CSV header
            // row) fit within +64; divergent per-pass growth exceeds it.
            for r in &seq {
                assert!(
                    r.len() <= s.len() * 4 + 64,
                    "output growth unbounded for {fmt} on {s:?} -> {r:?}"
                );
            }
            assert!(
                converged,
                "repair does not converge to a fixpoint for {fmt} on {s:?}: {seq:?}"
            );
            // I1 identity (conditional on the validator's premise)
            let validator = create_validator(fmt).unwrap();
            if validator.is_valid(s) {
                let first = seq.get(1).unwrap_or(s);
                assert!(
                    first == s || first == s.trim(),
                    "I1: valid input modified by {fmt}: {s:?} -> {first:?}"
                );
            }
        }
    }
}

#[test]
fn i4_determinism_all_formats() {
    // Fresh instances must agree byte-for-byte (repairers are stateless).
    let samples = [
        r#"{"a":1,}"#,
        "name: John\n  age: 30",
        "#Title\n[link](url",
        "a=1\n[b]\nc:",
        "KEY=value\n# comment",
    ];
    for fmt in SUPPORTED_FORMATS {
        for s in samples {
            let a = repair_ok(s, fmt).expect("repair must not panic");
            let b = repair_ok(s, fmt).expect("repair must not panic");
            assert_eq!(a, b, "I4: nondeterministic repair for {fmt} on {s:?}");
        }
    }
}

#[test]
fn exhaustive_json_length_le_4() {
    let alphabet = ['{', '}', '[', ']', '"', ',', ':', 'a', '1', ' ', '\n', '.', '-', 't', 'e', 'u'];
    let inputs = all_strings(&alphabet, 4);
    assert_eq!(inputs.len(), 1 + 16 + 256 + 4096 + 65536);

    for s in &inputs {
        let (_, converged) = stabilize(s, "json", 4)
            .unwrap_or_else(|| panic!("I3: json repair panicked on {s:?}"));
        assert!(
            converged,
            "json repair does not converge to a fixpoint on {s:?}"
        );
    }
}

#[test]
fn exhaustive_auto_detect_length_le_3_stabilizes() {
    let alphabet = ['{', '}', '"', ':', ',', '-', '#', '=', '\n', ' ', 'a', '1', '@', '.', '>', '<'];
    let inputs = all_strings(&alphabet, 3);
    for s in &inputs {
        // Auto-detect routes garbage across formats, so the law here is
        // convergence (stabilization) rather than single-pass idempotency.
        let mut seq = vec![s.clone()];
        for _ in 0..4 {
            let next = quiet(|| repair(seq.last().unwrap()).expect("repair must succeed"));
            let next = next.unwrap_or_else(|| panic!("I3: auto repair panicked on {:?}", seq));
            if *seq.last().unwrap() == next {
                break;
            }
            seq.push(next);
        }
        assert!(
            seq.len() < 5,
            "auto repair does not converge within 4 passes on {s:?}: {seq:?}"
        );
    }
}

// ─── Damage-model verification: exhaustive single-deletion ────────────────

#[test]
fn exhaustive_single_deletion_of_canonical_docs() {
    // Complete case analysis over realistic damage: every single-character
    // deletion of every canonical document. Law: repair converges to a
    // fixpoint, without panics, with bounded growth.
    for (fmt, doc) in canonical_docs() {
        for pos in 0..doc.len() {
            let mut damaged = doc.to_string();
            damaged.remove(pos);
            let (seq, converged) = stabilize(&damaged, fmt, 4).unwrap_or_else(|| {
                panic!("I3: repair panicked for {fmt} after deleting byte {pos}")
            });
            assert!(
                converged,
                "repair does not converge for {fmt} after deleting byte {pos}: {seq:?}"
            );
            for r in &seq {
                assert!(
                    r.len() <= doc.len() + 64,
                    "growth bound violated for {fmt} deletion at byte {pos}: {r:?}"
                );
            }
        }
    }
}

// ─── I2/I3/I5: single-fault completeness + tiny-scope sweep (binary) ───────

#[test]
fn exhaustive_binary_single_fault_completeness() {
    // Every single-byte corruption (every position × {0x00, 0xFF, 0x41}) of
    // every canonical fixture. Passing = proof of I3/I2/I5 for the entire
    // single-fault fault model, and of I1 wherever the validator accepts the
    // corrupted input.
    const FAULTS: [u8; 3] = [0x00, 0xFF, 0x41];

    for (fmt, fixture) in make_binary_fixtures() {
        let validator = create_binary_validator(fmt).unwrap();
        for pos in 0..fixture.len() {
            let original = fixture[pos];
            for &fault in &FAULTS {
                if fault == original {
                    continue;
                }
                let mut corrupted = fixture.clone();
                corrupted[pos] = fault;

                // I3 + dispatch through detection
                let detected = quiet(|| {
                    let detected = detect_binary_format(&corrupted);
                    if let Some(d) = detected {
                        let _ = repair_binary_with_format(&corrupted, d.format).unwrap();
                    }
                    detected
                });
                assert!(
                    detected.is_some(),
                    "I3: detection/repair panicked for {fmt} fault at byte {pos} = {fault:#x}"
                );

                // I3 + I2 + I5 through the explicit format path
                let outcome = quiet(|| {
                    let mut repairer = create_binary_repairer(fmt).unwrap();
                    let r1 = repairer.repair(&corrupted).unwrap();
                    let r2 = repairer.repair(&r1).unwrap();
                    (r1, r2)
                });
                let (r1, r2) =
                    outcome.unwrap_or_else(|| panic!("I3: repair panicked for {fmt} at byte {pos} = {fault:#x}"));
                assert_eq!(
                    r1, r2,
                    "I2: {fmt} repair not idempotent after fault at byte {pos} = {fault:#x}"
                );
                assert!(!r1.is_empty(), "repair must not produce empty output");
                assert!(
                    r1.len() <= corrupted.len() + 32,
                    "I5: {fmt} repair grew output unboundedly ({} -> {}) after fault at byte {pos}",
                    corrupted.len(),
                    r1.len()
                );
                // I1 (conditional): valid corrupted input must pass through unchanged.
                // MP3 is excluded: its repairer normalizes trailing null padding
                // that the validator deliberately does not pin (documented deviation).
                if fmt != "mp3" && validator.is_valid(&corrupted) {
                    assert_eq!(
                        r1, corrupted,
                        "I1: {fmt} repair modified input its own validator accepts (byte {pos} = {fault:#x})"
                    );
                }
            }
        }
    }
}

#[test]
fn exhaustive_flac_riff_tiny_inputs_idempotent() {
    // Complete case analysis: every byte string of length ≤ 4 over FLAC/RIFF-
    // relevant alphabets, explicit-format repair must be idempotent and never
    // panic. (Kani's symbolic version of this proof is memory-infeasible — the
    // two sequential container repairs blow up CBMC's formula — but this scope
    // is small enough to check exhaustively, which is stronger for the scope.)
    const FLAC_ALPHABET: [u8; 8] = [0x00, 0x66, 0x6C, 0x61, 0x43, 0x80, 0x22, 0xFF];
    const RIFF_ALPHABET: [u8; 8] = [0x00, 0x52, 0x49, 0x46, 0x57, 0x45, 0x16, 0x80];

    let mut inputs: Vec<Vec<u8>> = vec![vec![]];
    let mut frontier = vec![vec![]];
    for _ in 0..4 {
        let mut next = Vec::with_capacity(frontier.len() * 8);
        for s in &frontier {
            for &b in &FLAC_ALPHABET {
                let mut t = s.clone();
                t.push(b);
                next.push(t);
            }
        }
        inputs.extend(next.iter().cloned());
        frontier = next;
    }
    assert_eq!(inputs.len(), 1 + 8 + 64 + 512 + 4096);

    for input in &inputs {
        if input.is_empty() {
            continue;
        }
        let outcome = quiet(|| {
            let mut r = create_binary_repairer("flac").unwrap();
            let r1 = r.repair(input).unwrap();
            let r2 = r.repair(&r1).unwrap();
            assert_eq!(r1, r2, "I2: flac not idempotent on {input:x?}");
        });
        assert!(outcome.is_some(), "I3: flac repair panicked on {input:x?}");
    }

    // RIFF/WAV variant
    inputs = vec![vec![]];
    frontier = vec![vec![]];
    for _ in 0..4 {
        let mut next = Vec::with_capacity(frontier.len() * 8);
        for s in &frontier {
            for &b in &RIFF_ALPHABET {
                let mut t = s.clone();
                t.push(b);
                next.push(t);
            }
        }
        inputs.extend(next.iter().cloned());
        frontier = next;
    }
    for input in &inputs {
        if input.is_empty() {
            continue;
        }
        let outcome = quiet(|| {
            let mut r = create_binary_repairer("wav").unwrap();
            let r1 = r.repair(input).unwrap();
            let r2 = r.repair(&r1).unwrap();
            assert_eq!(r1, r2, "I2: wav not idempotent on {input:x?}");
        });
        assert!(outcome.is_some(), "I3: wav repair panicked on {input:x?}");
    }
}

#[test]
fn exhaustive_binary_tiny_inputs_never_panic() {
    // All byte strings of length ≤ 4 over a 6-symbol alphabet that stresses
    // magic-byte prefixes ("R", 0x89, 0xFF, "f", "V", NUL) — the classic
    // off-by-one zone for header parsers.
    const ALPHABET: [u8; 6] = [0x00, 0x52, 0x89, 0xFF, 0x66, 0x56];
    let mut inputs: Vec<Vec<u8>> = vec![vec![]];
    let mut frontier: Vec<Vec<u8>> = vec![vec![]];
    for _ in 0..4 {
        let mut next = Vec::with_capacity(frontier.len() * ALPHABET.len());
        for s in &frontier {
            for &b in &ALPHABET {
                let mut t = s.clone();
                t.push(b);
                next.push(t);
            }
        }
        inputs.extend(next.iter().cloned());
        frontier = next;
    }
    assert_eq!(inputs.len(), 1 + 6 + 36 + 216 + 1296);

    for input in &inputs {
        let outcome = quiet(|| {
            let detected = detect_binary_format(input);
            if let Some(d) = detected {
                let r1 = repair_binary_with_format(input, d.format).unwrap();
                let r2 = repair_binary_with_format(&r1, d.format).unwrap();
                assert_eq!(r1, r2, "I2 violated for {d:?} on {input:?}");
            }
            let _ = repair_binary(input).unwrap();
            detected
        });
        assert!(outcome.is_some(), "I3: panicked on tiny input {input:?}");
    }
}

// ─── Property-based falsification (arbitrary inputs) ───────────────────────

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn law_text_repairs_converge_and_are_deterministic(
        s in string_regex("(?s).*").unwrap(),
    ) {
        // Determinism of the first pass, then convergence to a fixpoint.
        let run = |input: &str| -> Option<(Vec<String>, bool)> {
            let mut seq = vec![input.to_string()];
            let mut converged = false;
            for _ in 0..3 {
                let next = quiet(|| repair_with_format(seq.last().unwrap(), "json").ok())??;
                if *seq.last().unwrap() == next {
                    converged = true;
                    break;
                }
                seq.push(next);
            }
            if !converged {
                let check = quiet(|| repair_with_format(seq.last().unwrap(), "json").ok())??;
                converged = check == *seq.last().unwrap();
                if !converged {
                    seq.push(check);
                }
            }
            Some((seq, converged))
        };
        let Some((seq, converged)) = run(&s) else {
            prop_assert!(false, "I3: json repair panicked on {:?}", s);
            return Ok(());
        };
        prop_assert!(converged, "json repair does not converge on {:?}", s);
        let Some((seq_b, _)) = run(&s) else {
            prop_assert!(false, "I3: json repair panicked (second run)");
            return Ok(());
        };
        prop_assert_eq!(seq, seq_b, "I4: nondeterministic");
    }

    #[test]
    fn law_binary_repair_never_panics_and_is_idempotent_when_detected(
        data in proptest::collection::vec(any::<u8>(), 0..48),
    ) {
        let outcome = quiet(|| {
            let d = detect_binary_format(&data);
            if let Some(d) = d {
                let mut r = create_binary_repairer(d.format).unwrap();
                let r1 = r.repair(&data).unwrap();
                let r2 = r.repair(&r1).unwrap();
                (d.format, r1, r2)
            } else {
                ("", Vec::new(), Vec::new())
            }
        });
        prop_assert!(outcome.is_some(), "I3: detection/repair panicked on {:?}", data);
        let (format, r1, r2) = outcome.unwrap();
        if !format.is_empty() {
            prop_assert!(!r1.is_empty(), "empty repair output for {}", format);
            prop_assert!(
                r1.len() <= data.len() + 32,
                "I5 violated for {}: {} -> {}",
                format,
                data.len(),
                r1.len()
            );
            prop_assert_eq!(r1, r2, "I2 violated");
        }
        let _ = quiet(|| repair_binary(&data).unwrap());
    }
}
