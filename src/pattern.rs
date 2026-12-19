//! Minimal hand-written pattern helpers used by the format repairers.
//!
//! These replace the small subset of `regex` crate operations that anyrepair
//! previously relied on. Each helper is purpose-built for a specific
//! transformation rather than implementing a general regex engine.

/// Replace every whole-word occurrence of any string in `words` using `map`.
///
/// Word boundaries follow `\b` semantics: a transition between a word char
/// and any other char (or the start/end of the string). At each scan
/// position, `words` are tried in order and the first match wins, mirroring
/// regex alternation (leftmost-first).
///
/// All `words` must be ASCII; the content may contain UTF-8. Non-ASCII
/// content is passed through verbatim.
pub fn replace_word_any<F: Fn(&str) -> String>(
    content: &str,
    words: &[&str],
    map: F,
) -> String {
    // Fast path: if no word appears as a substring, no whole-word match is possible.
    // `str::contains` is backed by memchr and much faster than the full scan.
    if !words.iter().any(|w| content.contains(w)) {
        return content.to_string();
    }

    let bytes = content.as_bytes();
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    let mut span = 0;
    while i < bytes.len() {
        let b = bytes[i];
        // Non-ASCII byte: skip the full UTF-8 sequence; it stays inside the
        // uncopied span and is emitted verbatim with the surrounding text.
        if b >= 0x80 {
            i += utf8_char_len(b).min(bytes.len() - i);
            continue;
        }
        let boundary_before = i == 0 || !prev_char_is_word(content, i);
        if boundary_before
            && let Some((w_idx, end)) = match_word_bytes(content, bytes, i, words) {
                out.push_str(&content[span..i]);
                out.push_str(&map(words[w_idx]));
                i = end;
                span = i;
                continue;
            }
        i += 1;
    }
    out.push_str(&content[span..]);
    out
}

/// Unicode word char semantics on bytes: if the char starting at byte `i` is
/// alphanumeric or `_` (identical to `char::is_alphanumeric() || c == '_'`),
/// return its byte length; otherwise `None`. Callers advance by the returned
/// length, which keeps the scan on char boundaries.
#[inline]
pub(crate) fn word_char_len_at(content: &str, bytes: &[u8], i: usize) -> Option<usize> {
    let b = bytes[i];
    if b.is_ascii_alphanumeric() || b == b'_' {
        Some(1)
    } else if b >= 0x80 {
        let c = content[i..].chars().next().unwrap();
        if c.is_alphanumeric() {
            Some(c.len_utf8())
        } else {
            None
        }
    } else {
        None
    }
}

/// True if the char immediately before byte `i` (a char boundary) is a word
/// char. `i` must be a char boundary; `i == 0` yields `false`.
#[inline]
pub(crate) fn prev_char_is_word(content: &str, i: usize) -> bool {
    content[..i]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// Skip ASCII and Unicode whitespace starting at byte `i`, returning the next
/// byte index. Equivalent to the `is_whitespace()` char loop.
#[inline]
pub(crate) fn skip_whitespace_bytes(content: &str, bytes: &[u8], mut i: usize) -> usize {
    let n = bytes.len();
    while i < n {
        let b = bytes[i];
        if b == b' ' || b == b'\n' || b == b'\t' || b == b'\r' {
            i += 1;
        } else if b >= 0x80 {
            let c = content[i..].chars().next().unwrap();
            if c.is_whitespace() {
                i += c.len_utf8();
            } else {
                break;
            }
        } else {
            break;
        }
    }
    i
}

/// UTF-8 sequence length from the leading byte.
///
/// A leading continuation byte (0x80–0xBF) is invalid UTF-8 but is treated as
/// a single byte so the scanner can resync without over-reading.
#[inline]
pub(crate) fn utf8_char_len(b: u8) -> usize {
    if b < 0xC0 { 1 } // ASCII (0x00–0x7F) or invalid leading continuation byte (0x80–0xBF)
    else if b < 0xE0 { 2 }
    else if b < 0xF0 { 3 }
    else { 4 }
}

/// If an ASCII word from `words` starts at byte `i` and is followed by a word
/// boundary, return `(word_index, end_byte)`.
fn match_word_bytes(
    content: &str,
    bytes: &[u8],
    i: usize,
    words: &[&str],
) -> Option<(usize, usize)> {
    let n = bytes.len();
    let b = bytes[i];
    for (idx, w) in words.iter().enumerate() {
        let wb = w.as_bytes();
        let len = wb.len();
        if wb[0] == b && i + len <= n && &bytes[i..i + len] == wb {
            let after = i + len;
            // `\b` semantics: the char AFTER the word must also be a
            // non-word char — and under Unicode `\w`, letters like `é`
            // count as word chars (byte 0xA9 alone must not fake a boundary).
            let boundary_after =
                after == n || word_char_len_at(content, bytes, after).is_none();
            if boundary_after {
                return Some((idx, after));
            }
        }
    }
    None
}

/// Replace curly/smart quote characters with straight ASCII equivalents.
pub fn replace_smart_quotes(content: &str) -> String {
    if !content.contains(&['\u{201c}', '\u{201d}', '\u{2018}', '\u{2019}'][..]) {
        return content.to_string();
    }
    content
        .chars()
        .map(|c| match c {
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2018}' | '\u{2019}' => '\'',
            other => other,
        })
        .collect()
}

/// Replace single-quoted strings `'...'` with double-quoted strings `"..."`.
///
/// Mirrors regex `'([^']*)'`: a single quote, zero or more non-quote chars,
/// then a closing single quote. The inner content is preserved verbatim.
/// Unmatched opening quotes are left intact.
pub fn replace_single_quotes(content: &str) -> String {
    if !content.contains('\'') {
        return content.to_string();
    }
    let mut out = String::with_capacity(content.len());
    let mut chars = content.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\'' {
            let mut inner = String::new();
            let mut closed = false;
            for nc in chars.by_ref() {
                if nc == '\'' {
                    closed = true;
                    break;
                }
                inner.push(nc);
            }
            if closed {
                out.push('"');
                out.push_str(&inner);
                out.push('"');
            } else {
                out.push('\'');
                out.push_str(&inner);
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- Tests for replace_word_any with non-ASCII content ---
    // These kill mutants in utf8_char_len and the non-ASCII branch of
    // replace_word_any that were missed by cargo-mutants.

    #[test]
    fn test_replace_word_any_non_ascii_before_target() {
        // "café" ends with é (2-byte UTF-8). "true" follows a space.
        // If utf8_char_len returns 1 for é, the scanner splits the
        // multi-byte sequence and may miss the word boundary.
        let input = "café true";
        let result = replace_word_any(input, &["true"], |_| "false".to_string());
        assert_eq!(result, "café false");
    }

    #[test]
    fn test_replace_word_any_non_ascii_after_target() {
        let input = "true café";
        let result = replace_word_any(input, &["true"], |_| "false".to_string());
        assert_eq!(result, "false café");
    }

    #[test]
    fn test_replace_word_any_non_ascii_at_start() {
        // 3-byte UTF-8 sequence (日本) at position 0, then target word.
        // Tests the i=0 + non-ASCII path in replace_word_any.
        let input = "日本 true";
        let result = replace_word_any(input, &["true"], |_| "false".to_string());
        assert_eq!(result, "日本 false");
    }

    #[test]
    fn test_replace_word_any_4byte_utf8_at_start() {
        // 😀 is a 4-byte UTF-8 sequence. If utf8_char_len returns 1 or 2,
        // the scanner would split the emoji and corrupt the output.
        let input = "😀 null";
        let result = replace_word_any(input, &["null"], |_| "None".to_string());
        assert_eq!(result, "😀 None");
    }

    #[test]
    fn test_replace_word_any_unicode_word_char_blocks_boundary() {
        // `\b` semantics under Unicode `\w`: `é` IS a word char, so there is
        // NO boundary between `é` and the target word — "cafétrue" must pass
        // through unchanged (a continuation byte like 0xA9 must not fake a
        // boundary). Divergence from the byte-level check is deliberate and
        // matches the `\b` contract documented on `replace_word_any`.
        let input = "cafétrue";
        let result = replace_word_any(input, &["true"], |_| "false".to_string());
        assert_eq!(result, "cafétrue");

        // Same on the trailing side: a word glued to a Unicode letter is not
        // terminated by a boundary either.
        let input2 = "Truecafé";
        let result2 = replace_word_any(input2, &["True"], |_| "true".to_string());
        assert_eq!(result2, "Truecafé");

        // A real boundary (space) still fires, and `é` elsewhere is untouched.
        let input3 = "café true";
        let result3 = replace_word_any(input3, &["true"], |_| "false".to_string());
        assert_eq!(result3, "café false");
    }

    #[test]
    fn test_replace_word_any_non_ascii_adjacent_no_space() {
        // Unicode punctuation/symbols (non-word under \w) keep the boundary
        // valid even with no space: `€` is not a letter, so `€true` matches.
        let input = "€true";
        let result = replace_word_any(input, &["true"], |_| "false".to_string());
        assert_eq!(result, "€false");
    }

    #[test]
    fn test_replace_word_any_preserves_non_ascii_in_output() {
        // Ensure non-ASCII content is copied verbatim through the output.
        let input = "naïve true résumé";
        let result = replace_word_any(input, &["true"], |_| "false".to_string());
        assert_eq!(result, "naïve false résumé");
    }

    #[test]
    fn test_replace_word_any_multiple_words_with_non_ascii() {
        let input = "café true null 日本 false";
        let result = replace_word_any(input, &["true", "null", "false"], |w| {
            format!("<{}>", w)
        });
        assert_eq!(result, "café <true> <null> 日本 <false>");
    }

    // --- Tests for replace_smart_quotes and replace_single_quotes ---

    #[test]
    fn test_replace_smart_quotes_basic() {
        let input = "\u{201C}hello\u{201D}";
        let result = replace_smart_quotes(input);
        assert_eq!(result, "\"hello\"");
    }

    #[test]
    fn test_replace_single_quotes_basic() {
        let input = "'hello'";
        let result = replace_single_quotes(input);
        assert_eq!(result, "\"hello\"");
    }

    #[test]
    fn test_replace_single_quotes_unclosed() {
        let input = "'hello";
        let result = replace_single_quotes(input);
        assert_eq!(result, "'hello");
    }

    // --- formalmethods bounded proofs ---
    // Exhaustive finite-domain checks over a 16-symbol alphabet (incl.
    // multi-byte UTF-8 lead/continuation coverage). A panic inside a harness
    // is reported as `Violated`, so these double as never-panics proofs.

    use formalmethods::{ProofOptions, ProofVerdict, proof};

    const BMC_ALPHA: &[char] = &[
        'a', '_', '1', ' ', '\t', '\n', '\r', '\u{a0}', '\u{2003}', ':', ',', '"', '{', '[', '<', '-',
        '+', '=', '`', 'é', '中',
    ];

    fn sym_string(len: usize) -> String {
        (0..len).map(|_| proof::any_of(BMC_ALPHA)).collect()
    }

    fn proof_opts() -> ProofOptions {
        ProofOptions {
            execution_budget: 400_000,
            ..proof::default_options()
        }
    }

    #[test]
    fn proof_utf8_char_len_partition() {
        let r = proof::verify(|| {
            let b = proof::any::<u8>();
            let len = utf8_char_len(b);
            proof::assert((1..=4).contains(&len), "utf8_char_len in 1..=4");
            proof::assert((len == 1) == (b < 0xC0), "lead < 0xC0 -> 1");
            proof::assert((len == 2) == (0xC0..0xE0).contains(&b), "0xC0..0xE0 -> 2");
            proof::assert((len == 3) == (0xE0..0xF0).contains(&b), "0xE0..0xF0 -> 3");
            proof::assert((len == 4) == (b >= 0xF0), ">= 0xF0 -> 4");
        });
        assert_eq!(r.verdict, ProofVerdict::Verified);
    }

    #[test]
    fn proof_word_char_len_at_char_semantics() {
        let r = proof::verify_with(&proof_opts(), || {
            let s = sym_string(3);
            let bytes = s.as_bytes();
            let k = proof::any_of(&[0usize, 1, 2, 3]);
            let i = s.char_indices().nth(k).map(|(b, _)| b).unwrap_or(s.len());
            proof::assume(i < s.len());
            let c = s[i..].chars().next().unwrap();
            let expected = if c.is_alphanumeric() || c == '_' {
                Some(c.len_utf8())
            } else {
                None
            };
            proof::assert(
                word_char_len_at(&s, bytes, i) == expected,
                "word_char_len_at matches char semantics",
            );
        });
        assert_eq!(r.verdict, ProofVerdict::Verified);
    }

    #[test]
    fn proof_prev_char_is_word() {
        let r = proof::verify_with(&proof_opts(), || {
            let s = sym_string(3);
            let k = proof::any_of(&[1usize, 2, 3]);
            let i = s.char_indices().nth(k).map(|(b, _)| b).unwrap_or(s.len());
            let expected = s[..i]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
            proof::assert(
                prev_char_is_word(&s, i) == expected,
                "prev_char_is_word matches previous char",
            );
        });
        assert_eq!(r.verdict, ProofVerdict::Verified);
    }

    #[test]
    fn proof_skip_whitespace_bytes() {
        let r = proof::verify_with(&proof_opts(), || {
            let s = sym_string(3);
            let bytes = s.as_bytes();
            let k = proof::any_of(&[0usize, 1, 2, 3]);
            let i = s.char_indices().nth(k).map(|(b, _)| b).unwrap_or(s.len());
            let expected = s[i..]
                .char_indices()
                .find(|(_, c)| !c.is_whitespace())
                .map(|(off, _)| i + off)
                .unwrap_or(s.len());
            proof::assert(
                skip_whitespace_bytes(&s, bytes, i) == expected,
                "skip_whitespace_bytes matches char scan",
            );
        });
        assert_eq!(r.verdict, ProofVerdict::Verified);
    }

    #[test]
    fn proof_replace_word_any_idempotent() {
        // Constant replacement "Z" is not a target word, so a second pass
        // must be the identity.
        let r = proof::verify_with(&proof_opts(), || {
            let s = sym_string(3);
            let once = replace_word_any(&s, &["a", "b"], |_| "Z".to_string());
            let twice = replace_word_any(&once, &["a", "b"], |_| "Z".to_string());
            proof::assert(once == twice, "replace_word_any is idempotent");
        });
        assert_eq!(r.verdict, ProofVerdict::Verified);
    }

    /// Former Kani `replace_smart_quotes_is_idempotent` — 4^4 = 256 paths.
    #[test]
    fn proof_quote_normalization_idempotent() {
        const QUOTE_ALPHA: &[char] = &['a', ' ', '\'', '\u{2018}'];
        let r = proof::verify(|| {
            let s: String = (0..4).map(|_| proof::any_of(QUOTE_ALPHA)).collect();
            let once = replace_single_quotes(&replace_smart_quotes(&s));
            let twice = replace_single_quotes(&replace_smart_quotes(&once));
            proof::assert(once == twice, "smart+single quote normalization idempotent");
        });
        assert_eq!(r.verdict, ProofVerdict::Verified);
    }
}
