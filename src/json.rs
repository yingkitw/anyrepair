//! JSON repair module
//!
//! Provides comprehensive JSON repair functionality with multiple strategies
//! for fixing common JSON issues from LLM outputs.

use std::borrow::Cow;

use crate::error::Result;
use crate::json_util::{is_valid_json, validate_json_errors};
use crate::pattern::{replace_single_quotes, replace_smart_quotes, replace_word_any};
use crate::traits::{Repair, RepairStrategy, Validator};

// ============================================================================
// JSON Validator
// ============================================================================

/// JSON validator
pub struct JsonValidator;

impl Validator for JsonValidator {
    fn is_valid(&self, content: &str) -> bool {
        is_valid_json(content)
    }

    fn validate(&self, content: &str) -> Vec<String> {
        validate_json_errors(content)
    }
}

#[cfg(test)]
mod validator_tests {
    use super::*;

    #[test]
    fn test_valid_json() {
        let validator = JsonValidator;
        assert!(validator.is_valid(r#"{"key": "value"}"#));
    }

    #[test]
    fn test_invalid_json() {
        let validator = JsonValidator;
        assert!(!validator.is_valid(r#"{"key": "value",}"#));
    }

    #[test]
    fn test_validate_errors() {
        let validator = JsonValidator;
        let errors = validator.validate(r#"{"key": "value",}"#);
        assert!(!errors.is_empty());
    }
}

// ============================================================================
// Pattern Helpers
// ============================================================================

/// Words recognized as boolean literals (regex `\b(True|False|TRUE|FALSE|true|false)\b`).
const BOOLEAN_WORDS: &[&str] = &["True", "False", "TRUE", "FALSE", "true", "false"];

/// Words recognized as boolean variants (regex `\b(yes|no|on|off|...)\b`).
const BOOLEAN_VARIANT_WORDS: &[&str] = &[
    "yes", "no", "on", "off", "Yes", "No", "On", "Off", "YES", "NO", "ON", "OFF",
];

/// Words normalized to `null` (regex `\b(Null|NULL|null|None|NONE|none|nil|NIL)\b`).
const NULL_WORDS: &[&str] = &["Null", "NULL", "null", "None", "NONE", "none", "nil", "NIL"];

/// Words normalized to `null` (regex `\b(undefined|Undefined|UNDEFINED)\b`).
const UNDEFINED_WORDS: &[&str] = &["undefined", "Undefined", "UNDEFINED"];

/// `,(\s*[}\]])` → `$1`: drop a comma that precedes optional whitespace and a
/// closing `}` or `]`.
fn fix_trailing_commas(content: &str) -> String {
    // Convergent: stripping one comma can expose another (",,}" → ",}"),
    // so iterate until stable. Each iteration strictly shortens the input,
    // so this terminates after at most content.len() iterations.
    // Fast path: no comma → no trailing comma is possible; skip the copy.
    if !content.contains(',') {
        return content.to_string();
    }
    let mut current = content.to_string();
    loop {
        let bytes = current.as_bytes();
        let n = bytes.len();
        let mut out = String::with_capacity(current.len());
        let mut i = 0;
        let mut span = 0;
        let mut changed = false;
        while i < n {
            let b = bytes[i];
            if b >= 0x80 {
                i += crate::pattern::utf8_char_len(b).min(n - i);
                continue;
            }
            if b == b',' {
                let j = crate::pattern::skip_whitespace_bytes(&current, bytes, i + 1);
                if j < n && (bytes[j] == b'}' || bytes[j] == b']') {
                    // Drop the comma; the whitespace and bracket stay in the span.
                    out.push_str(&current[span..i]);
                    i += 1;
                    span = i;
                    changed = true;
                    continue;
                }
            }
            i += 1;
        }
        out.push_str(&current[span..]);
        if !changed {
            return current;
        }
        current = out;
    }
}

/// `(^|\s|,|\{)\s*(\w+)\s*:` → `$1"$2":`: quote an unquoted JSON key.
fn add_missing_quotes(content: &str) -> String {
    let bytes = content.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    let mut span = 0;
    while i < n {
        if let Some((g1_start, g1_end, key_start, key_end, colon)) =
            match_missing_quotes(content, bytes, i)
        {
            out.push_str(&content[span..g1_start]);
            out.push_str(&content[g1_start..g1_end]);
            out.push('"');
            // Only the word chars get quoted: the `\s*` between key and colon
            // is consumed by the regex and must not leak inside the quotes
            // (`"key "` would silently corrupt the key name).
            out.push_str(&content[key_start..key_end]);
            out.push_str("\":");
            i = colon + 1;
            span = i;
            continue;
        }
        let b = bytes[i];
        i += if b >= 0x80 {
            crate::pattern::utf8_char_len(b).min(n - i)
        } else {
            1
        };
    }
    out.push_str(&content[span..]);
    out
}

/// Try to match `(^|\s|,|\{)\s*(\w+)\s*:` starting at byte `i`.
/// Returns `(group1_start, group1_end, key_start, key_end, colon)` where
/// `key_end` is the end of the `\w+` run (word chars only) and `colon` is
/// the `:` byte index; the caller emits the `:` itself.
fn match_missing_quotes(content: &str, bytes: &[u8], i: usize) -> Option<(usize, usize, usize, usize, usize)> {
    // Alternation `(^|\s|,|\{)` is tried in order: `^` first (only at i==0),
    // then a single whitespace/comma/brace char consumed as group1.
    if i == 0
        && let Some((key_start, key_end, colon)) = match_key_rest(content, bytes, i)
    {
        return Some((0, 0, key_start, key_end, colon));
    }
    let b = bytes[i];
    let group1_len = if b == b',' || b == b'{' || b.is_ascii_whitespace() {
        1
    } else if b >= 0x80 {
        let c = content[i..].chars().next().unwrap();
        if c.is_whitespace() {
            c.len_utf8()
        } else {
            0
        }
    } else {
        0
    };
    if group1_len > 0
        && let Some((key_start, key_end, colon)) = match_key_rest(content, bytes, i + group1_len)
    {
        return Some((i, i + group1_len, key_start, key_end, colon));
    }
    None
}

/// Match `\s*(\w+)\s*:` starting at byte `start`. Returns
/// `(key_start, key_end, colon)`: `key_end` is the end of the `\w+` run
/// (word chars only), `colon` is the `:` byte index.
fn match_key_rest(content: &str, bytes: &[u8], start: usize) -> Option<(usize, usize, usize)> {
    use crate::pattern::{skip_whitespace_bytes, word_char_len_at};

    let n = bytes.len();
    let mut j = skip_whitespace_bytes(content, bytes, start);
    let key_start = j;
    while j < n {
        match word_char_len_at(content, bytes, j) {
            Some(len) => j += len,
            None => break,
        }
    }
    if j == key_start {
        return None;
    }
    let key_end = j;
    j = skip_whitespace_bytes(content, bytes, j);
    if j < n && bytes[j] == b':' {
        Some((key_start, key_end, j))
    } else {
        None
    }
}

/// `\b0+(\d+)\b` → `$1`: strip leading zeros from an all-digit number token.
fn fix_leading_zeros(content: &str) -> String {
    use crate::pattern::{prev_char_is_word, utf8_char_len, word_char_len_at};

    let bytes = content.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    let mut span = 0;
    while i < n {
        let b = bytes[i];
        if b >= 0x80 {
            i += utf8_char_len(b).min(n - i);
            continue;
        }
        if b.is_ascii_digit() && (i == 0 || !prev_char_is_word(content, i)) {
            let run_start = i;
            while i < n && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let run = &content[run_start..i];
            let boundary_after = i == n || word_char_len_at(content, bytes, i).is_none();
            if boundary_after && run.len() >= 2 && run.starts_with('0') {
                let sig = run.trim_start_matches('0');
                out.push_str(&content[span..run_start]);
                out.push_str(if sig.is_empty() { "0" } else { sig });
                span = i;
            }
            continue;
        }
        i += 1;
    }
    out.push_str(&content[span..]);
    out
}

/// `\b(\d+)\.\s*([,}\]])` → `$1$2`: drop a trailing dot before a delimiter.
fn fix_trailing_dots(content: &str) -> String {
    use crate::pattern::{prev_char_is_word, utf8_char_len, skip_whitespace_bytes};

    let bytes = content.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    let mut span = 0;
    while i < n {
        let b = bytes[i];
        if b >= 0x80 {
            i += utf8_char_len(b).min(n - i);
            continue;
        }
        if b.is_ascii_digit() && (i == 0 || !prev_char_is_word(content, i)) {
            let d_start = i;
            while i < n && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < n && bytes[i] == b'.' {
                let j = skip_whitespace_bytes(content, bytes, i + 1);
                // Strip a trailing dot before a delimiter or at end-of-input
                // ("1." → "1"); previously the EOS case was missed, so the fix
                // only landed on the repair pass after braces were added.
                if j >= n || bytes[j] == b',' || bytes[j] == b'}' || bytes[j] == b']' {
                    out.push_str(&content[span..d_start]);
                    out.push_str(&content[d_start..i]);
                    if j < n {
                        out.push(bytes[j] as char);
                    }
                    i = j + 1;
                    span = i.min(n);
                    continue;
                }
            }
            continue;
        }
        i += 1;
    }
    out.push_str(&content[span..]);
    out
}

/// `\b(\d+\.\d+)\.(\d+)\b` → `$1$2`: drop the second dot in a multi-dotted number.
fn fix_multiple_dots(content: &str) -> String {
    use crate::pattern::{prev_char_is_word, utf8_char_len, word_char_len_at};

    let bytes = content.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    let mut span = 0;
    while i < n {
        let b = bytes[i];
        if b >= 0x80 {
            i += utf8_char_len(b).min(n - i);
            continue;
        }
        if b.is_ascii_digit() && (i == 0 || !prev_char_is_word(content, i)) {
            // \d+
            let d1 = i;
            while i < n && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < n && bytes[i] == b'.' {
                let after_dot = i + 1;
                let d2 = after_dot;
                let mut k = after_dot;
                while k < n && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > d2 && k < n && bytes[k] == b'.' {
                    let d3 = k + 1;
                    let mut m = d3;
                    while m < n && bytes[m].is_ascii_digit() {
                        m += 1;
                    }
                    if m > d3 {
                        let boundary_after = m == n || word_char_len_at(content, bytes, m).is_none();
                        if boundary_after {
                            // group1 = bytes[d1..k] (digits.digits), group2 = bytes[d3..m]
                            out.push_str(&content[span..d1]);
                            out.push_str(&content[d1..k]);
                            out.push_str(&content[d3..m]);
                            i = m;
                            span = i;
                            continue;
                        }
                    }
                }
            }
            continue;
        }
        i += 1;
    }
    out.push_str(&content[span..]);
    out
}

/// `\b(\d+)\s*(\+|-)\s*(\d+)\b` → `$1e$2$3`: rewrite `N +/- M` as scientific notation.
fn fix_scientific(content: &str) -> String {
    use crate::pattern::{prev_char_is_word, skip_whitespace_bytes, utf8_char_len, word_char_len_at};

    let bytes = content.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    let mut span = 0;
    while i < n {
        let b = bytes[i];
        if b >= 0x80 {
            i += utf8_char_len(b).min(n - i);
            continue;
        }
        if b.is_ascii_digit() && (i == 0 || !prev_char_is_word(content, i)) {
            let d1 = i;
            while i < n && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let j = skip_whitespace_bytes(content, bytes, i);
            if j < n && (bytes[j] == b'+' || bytes[j] == b'-') {
                let sign = bytes[j];
                let d3 = skip_whitespace_bytes(content, bytes, j + 1);
                let mut k = d3;
                while k < n && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > d3 {
                    let boundary_after = k == n || word_char_len_at(content, bytes, k).is_none();
                    if boundary_after {
                        out.push_str(&content[span..d1]);
                        out.push_str(&content[d1..i]);
                        out.push('e');
                        out.push(sign as char);
                        out.push_str(&content[d3..k]);
                        i = k;
                        span = i;
                        continue;
                    }
                }
            }
            continue;
        }
        i += 1;
    }
    out.push_str(&content[span..]);
    out
}

/// After a closing `}` or `]`, decide whether the remaining content is
/// trailing prose (returns `true` → strip) or more structured data (`false`).
/// `after` is the byte index just past the closing bracket (a char boundary).
fn closing_bracket_ends_json(content: &str, after: usize) -> bool {
    let rest = &content[after..];
    let mut idx = 0usize;
    let mut crossed_newline = false;
    let mut first: Option<char> = None;
    // Same whitespace set as the original char-based scan: ' ', '\n', '\t', '\r'
    // (deliberately NOT the full `is_whitespace()` — e.g. U+00A0 terminates
    // the skip and is treated as prose).
    for c in rest.chars() {
        if c == ' ' || c == '\n' || c == '\t' || c == '\r' {
            if c == '\n' {
                crossed_newline = true;
            }
            idx += c.len_utf8();
        } else {
            first = Some(c);
            break;
        }
    }

    let Some(c) = first else {
        // Only whitespace to EOF: trailing prose.
        return true;
    };
    if c == ',' || c == '{' || c == '[' {
        return false;
    }
    if !c.is_alphanumeric() && c != '"' {
        return true;
    }
    if crossed_newline && c.is_alphanumeric() {
        // After a newline, alphanumeric text could be trailing prose. But only
        // strip if the remaining content has no structural characters
        // ({, [, =, :) that indicate structured data (e.g. TOML).
        let bytes = &rest.as_bytes()[idx..];
        let has_structure = bytes.contains(&b'{')
            || bytes.contains(&b'[')
            || bytes.contains(&b'=')
            || bytes.contains(&b':');
        return !has_structure;
    }
    false
}

// ============================================================================
// Repair Strategies
// ============================================================================

/// Strategy to strip trailing content after JSON closes
pub struct StripTrailingContentStrategy;

impl RepairStrategy for StripTrailingContentStrategy {
    fn name(&self) -> &str {
        "StripTrailingContent"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        // Byte-span scan: no `Vec<char>` materialization (the old version
        // allocated 4 bytes per char) and no per-byte pushes - untouched
        // runs are copied once as a span when the scan ends.
        let bytes = content.as_bytes();
        let n = bytes.len();
        let mut result = String::with_capacity(content.len());
        let mut brace_count: i64 = 0;
        let mut bracket_count: i64 = 0;
        let mut in_string = false;
        let mut escape_next = false;
        let mut i = 0usize;

        while i < n {
            let b = bytes[i];
            // Non-ASCII never matches a structural arm; keep it in the span.
            if b >= 0x80 {
                i += crate::pattern::utf8_char_len(b).min(n - i);
                continue;
            }
            if escape_next {
                // Consume the escaped byte (continuation bytes of a
                // multi-byte char fall into the >= 0x80 arm above).
                escape_next = false;
                i += 1;
                continue;
            }
            match b {
                b'\\' if in_string => {
                    escape_next = true;
                    i += 1;
                }
                b'"' => {
                    in_string = !in_string;
                    i += 1;
                }
                b'{' if !in_string => {
                    brace_count += 1;
                    i += 1;
                }
                b'}' if !in_string => {
                    brace_count -= 1;
                    if brace_count == 0
                        && bracket_count == 0
                        && closing_bracket_ends_json(content, i + 1)
                    {
                        // Everything after the end of the JSON document is
                        // trailing content - including structural chars.
                        // Continuing here previously produced unbalanced
                        // output for degenerate inputs (non-idempotent).
                        result.push_str(&content[..=i]);
                        return Ok(Cow::Owned(result));
                    }
                    i += 1;
                }
                b'[' if !in_string => {
                    bracket_count += 1;
                    i += 1;
                }
                b']' if !in_string => {
                    bracket_count -= 1;
                    if brace_count == 0
                        && bracket_count == 0
                        && closing_bracket_ends_json(content, i + 1)
                    {
                        result.push_str(&content[..=i]);
                        return Ok(Cow::Owned(result));
                    }
                    i += 1;
                }
                _ => i += 1,
            }
        }
        // No clean end found: the document is truncated; keep everything.
        result.push_str(content);
        Ok(Cow::Owned(result))
    }

    fn priority(&self) -> u8 {
        100
    }
}

/// Strategy to fix trailing commas
pub struct FixTrailingCommasStrategy;

impl RepairStrategy for FixTrailingCommasStrategy {
    fn name(&self) -> &str {
        "FixTrailingCommas"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(fix_trailing_commas(content)))
    }

    fn priority(&self) -> u8 {
        90
    }
}

/// Strategy to fix single quotes
pub struct FixSingleQuotesStrategy;

impl RepairStrategy for FixSingleQuotesStrategy {
    fn name(&self) -> &str {
        "FixSingleQuotes"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(replace_single_quotes(content)))
    }

    fn priority(&self) -> u8 {
        85
    }
}

/// Strategy to add missing quotes around keys
pub struct AddMissingQuotesStrategy;

impl RepairStrategy for AddMissingQuotesStrategy {
    fn name(&self) -> &str {
        "AddMissingQuotes"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(add_missing_quotes(content)))
    }

    fn priority(&self) -> u8 {
        80
    }
}

/// Strategy to fix malformed numbers
pub struct FixMalformedNumbersStrategy;

impl RepairStrategy for FixMalformedNumbersStrategy {
    fn name(&self) -> &str {
        "FixMalformedNumbers"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        // Fast path: all four sub-fixes only trigger on ASCII digits.
        if !content.bytes().any(|b| b.is_ascii_digit()) {
            return Ok(Cow::Borrowed(content));
        }
        let mut result = content.to_string();
        result = fix_leading_zeros(&result);
        result = fix_trailing_dots(&result);
        result = fix_multiple_dots(&result);
        result = fix_scientific(&result);
        Ok(Cow::Owned(result))
    }

    fn priority(&self) -> u8 {
        75
    }
}

/// Strategy to fix boolean and null values
pub struct FixBooleanNullStrategy;

impl RepairStrategy for FixBooleanNullStrategy {
    fn name(&self) -> &str {
        "FixBooleanNull"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let mut result = replace_word_any(content, BOOLEAN_WORDS, |w| {
            // All BOOLEAN_WORDS are true/false case variants; map by case.
            if w.eq_ignore_ascii_case("true") {
                "true".to_string()
            } else {
                "false".to_string()
            }
        });
        result = replace_word_any(&result, NULL_WORDS, |_| "null".to_string());
        result = replace_word_any(&result, UNDEFINED_WORDS, |_| "null".to_string());
        Ok(Cow::Owned(result))
    }

    fn priority(&self) -> u8 {
        70
    }
}

/// Strategy to normalize smart/curly quotes to straight quotes
pub struct FixSmartQuotesStrategy;

impl RepairStrategy for FixSmartQuotesStrategy {
    fn name(&self) -> &str {
        "FixSmartQuotes"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(replace_smart_quotes(content)))
    }

    fn priority(&self) -> u8 {
        90
    }
}

/// Strategy to recognize boolean variants (yes/no, on/off, 1/0 as bare words)
pub struct FixBooleanVariantsStrategy;

impl RepairStrategy for FixBooleanVariantsStrategy {
    fn name(&self) -> &str {
        "FixBooleanVariants"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(replace_word_any(content, BOOLEAN_VARIANT_WORDS, |w| {
            // All BOOLEAN_VARIANT_WORDS are yes/no/on/off case variants.
            if w.eq_ignore_ascii_case("yes") || w.eq_ignore_ascii_case("on") {
                "true".to_string()
            } else {
                "false".to_string()
            }
        })))
    }

    fn priority(&self) -> u8 {
        68
    }
}

/// Strategy to extract JSON from surrounding prose/preamble
pub struct ExtractJsonFromProseStrategy;

impl RepairStrategy for ExtractJsonFromProseStrategy {
    fn name(&self) -> &str {
        "ExtractJsonFromProse"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let trimmed = content.trim();

        // If already starts with { or [, no extraction needed
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            return Ok(Cow::Owned(trimmed.to_string()));
        }

        // Only extract if there's actual prose text before the JSON block.
        // Find the first { or [ and check that preceding text is prose, not a JSON fragment.
        if let Some(pos) = trimmed.find('{').or_else(|| trimmed.find('[')) {
            let prefix = &trimmed[..pos];
            // Prose detection: prefix must NOT contain double quotes (JSON fragments always do)
            // and must have 3+ consecutive alphabetic chars (a real word/sentence).
            // This prevents false positives on streaming JSON chunks where key names
            // like "name" or "profile" precede a nested {.
            let has_prose = !prefix.contains('"')
                && prefix
                    .split(|c: char| !c.is_alphabetic())
                    .any(|word| word.chars().count() >= 3);

            if !has_prose {
                return Ok(Cow::Borrowed(content));
            }

            let extracted = &trimmed[pos..];
            // Trim trailing non-JSON content
            let mut brace_depth = 0i32;
            let mut bracket_depth = 0i32;
            let mut end_pos = 0usize;

            for (i, ch) in extracted.char_indices() {
                match ch {
                    '{' => brace_depth += 1,
                    '}' => {
                        brace_depth -= 1;
                        if brace_depth == 0 && bracket_depth == 0 {
                            end_pos = i + 1;
                            break;
                        }
                    }
                    '[' => bracket_depth += 1,
                    ']' => {
                        bracket_depth -= 1;
                        if brace_depth == 0 && bracket_depth == 0 {
                            end_pos = i + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }

            // Only extract if we found a balanced JSON structure.
            // If braces don't balance, this is a JSON fragment (e.g. from streaming), not prose+JSON.
            if end_pos > 0 {
                return Ok(Cow::Owned(extracted[..end_pos].to_string()));
            }

            return Ok(Cow::Borrowed(content));
        }

        Ok(Cow::Borrowed(content))
    }

    fn priority(&self) -> u8 {
        95
    }
}

/// Strategy to add missing braces
pub struct AddMissingBracesStrategy;

impl RepairStrategy for AddMissingBracesStrategy {
    fn name(&self) -> &str {
        "AddMissingBraces"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let trimmed = content.trim();

        if trimmed.is_empty() {
            return Ok(Cow::Owned("{}".to_string()));
        }

        let mut result = trimmed.to_string();
        let open_braces = trimmed.matches('{').count();
        let close_braces = trimmed.matches('}').count();
        let open_brackets = trimmed.matches('[').count();
        let close_brackets = trimmed.matches(']').count();

        if open_braces > close_braces {
            result.push_str(&"}".repeat(open_braces - close_braces));
        }

        if open_brackets > close_brackets {
            result.push_str(&"]".repeat(open_brackets - close_brackets));
        }

        // Wrap bare content in an object — but only when the content carries
        // no structural brackets at all. Wrapping brace-bearing garbage (e.g.
        // "}") produced unbalanced output that later passes kept rewriting
        // (non-idempotent); unfixable input is best left unchanged.
        let has_structural = trimmed.contains('{')
            || trimmed.contains('}')
            || trimmed.contains('[')
            || trimmed.contains(']');
        if !result.starts_with('{') && !result.starts_with('[') && !has_structural {
            result = format!("{{{}}}", result);
        }

        Ok(Cow::Owned(result))
    }

    fn priority(&self) -> u8 {
        // Above the content-level fixes (quotes 80, numbers 75, booleans 68):
        // structural completion must happen first, otherwise those fixes only
        // see brace-less text on the first pass and land one pass late
        // (non-idempotent).
        82
    }
}

/// Strategy for agentic AI response repair
pub struct FixAgenticAiResponseStrategy;

impl RepairStrategy for FixAgenticAiResponseStrategy {
    fn name(&self) -> &str {
        "FixAgenticAiResponse"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let mut result = content.to_string();

        result = replace_word_any(&result, UNDEFINED_WORDS, |_| "null".to_string());
        result = fix_trailing_commas(&result);
        result = replace_single_quotes(&result);

        Ok(Cow::Owned(result))
    }

    fn priority(&self) -> u8 {
        50
    }
}

/// Strategy to strip JavaScript-style comments from JSON
pub struct StripJsCommentsStrategy;

impl RepairStrategy for StripJsCommentsStrategy {
    fn name(&self) -> &str {
        "StripJsComments"
    }

    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        if !content.contains("//") && !content.contains("/*") {
            return Ok(Cow::Borrowed(content));
        }
        let mut result = String::with_capacity(content.len());
        let mut in_string = false;
        let mut escaped = false;
        let mut chars = content.chars().peekable();

        while let Some(c) = chars.next() {
            match c {
                '\\' if in_string => {
                    // Toggle escape state
                    escaped = !escaped;
                    result.push(c);
                }
                '"' if !escaped => {
                    in_string = !in_string;
                    result.push(c);
                }
                '/' if !in_string => {
                    if let Some(&'/') = chars.peek() {
                        // Single-line comment: //
                        while chars.next() != Some('\n') && chars.peek().is_some() {
                            // Skip until newline
                        }
                    } else if let Some(&'*') = chars.peek() {
                        // Multi-line comment: /*
                        chars.next(); // consume '*'
                        loop {
                            match chars.next() {
                                Some('*') => {
                                    if chars.peek() == Some(&'/') {
                                        chars.next(); // consume '/'
                                        break;
                                    }
                                }
                                Some(_) => continue,
                                None => break,
                            }
                        }
                    } else {
                        result.push(c);
                    }
                    escaped = false;
                }
                _ => {
                    result.push(c);
                    // Reset escape state for non-backslash characters
                    if c != '\\' {
                        escaped = false;
                    }
                }
            }
        }

        Ok(Cow::Owned(result))
    }

    fn priority(&self) -> u8 {
        95
    }
}

// ============================================================================
// JSON Repairer
// ============================================================================

/// JSON repairer that can fix common JSON issues
///
/// Uses trait-based composition with GenericRepairer for better modularity
pub struct JsonRepairer {
    pub inner: crate::repairer_base::GenericRepairer,
}

impl JsonRepairer {
    /// Create a new JSON repairer
    pub fn new() -> Self {
        let strategies: Vec<Box<dyn RepairStrategy>> = vec![
            Box::new(ExtractJsonFromProseStrategy),
            Box::new(StripTrailingContentStrategy),
            Box::new(StripJsCommentsStrategy),
            Box::new(FixSmartQuotesStrategy),
            Box::new(AddMissingQuotesStrategy),
            Box::new(FixTrailingCommasStrategy),
            Box::new(AddMissingBracesStrategy),
            Box::new(FixSingleQuotesStrategy),
            Box::new(FixMalformedNumbersStrategy),
            Box::new(FixBooleanNullStrategy),
            Box::new(FixBooleanVariantsStrategy),
            Box::new(FixAgenticAiResponseStrategy),
        ];

        let validator: Box<dyn Validator> = Box::new(JsonValidator);
        let inner = crate::repairer_base::GenericRepairer::new(validator, strategies);

        Self { inner }
    }
}

impl Default for JsonRepairer {
    fn default() -> Self {
        Self::new()
    }
}

impl Repair for JsonRepairer {
    fn repair(&mut self, content: &str) -> Result<String> {
        self.inner.repair(content)
    }

    fn needs_repair(&self, content: &str) -> bool {
        self.inner.needs_repair(content)
    }

    fn confidence(&self, content: &str) -> f64 {
        // Use custom confidence calculation for JSON
        if self.inner.validator().is_valid(content) {
            return 1.0;
        }

        let mut score: f64 = 0.0;

        if content.contains('{') || content.contains('[') {
            score += 0.3;
        }

        if content.contains(':') {
            score += 0.2;
        }

        if content.contains('"') {
            score += 0.2;
        }

        if content.contains(',') {
            score += 0.1;
        }

        let open_braces = content.matches('{').count();
        let close_braces = content.matches('}').count();
        let open_brackets = content.matches('[').count();
        let close_brackets = content.matches(']').count();

        if open_braces == close_braces && open_brackets == close_brackets {
            score += 0.2;
        }

        score.min(1.0_f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- StripTrailingContentStrategy (byte-span rewrite regression guards) ---

    fn strip(content: &str) -> String {
        StripTrailingContentStrategy.apply(content).unwrap().into_owned()
    }

    #[test]
    fn test_strip_trailing_content_cases() {
        // Prose on a NEWLINE after a closed document is stripped (when it
        // carries no structural chars).
        assert_eq!(strip("{\"a\":1}\nextra prose here"), "{\"a\":1}");
        // Same-line prose is KEPT (the strip decision requires a newline —
        // long-standing behavior, preserved by the byte rewrite).
        assert_eq!(strip("{\"a\":1} extra prose here"), "{\"a\":1} extra prose here");
        // Trailing whitespace only.
        assert_eq!(strip("{\"a\":1} \t\n"), "{\"a\":1}");
        // A second document keeps the scanner going: nothing is stripped.
        assert_eq!(strip("{} {}"), "{} {}");
        // Structural chars after a newline survive (looks like more data).
        assert_eq!(strip("{}\nx = 1"), "{}\nx = 1");
    }

    #[test]
    fn test_strip_trailing_content_string_awareness() {
        // Brackets inside strings must not count; escaped quote must not
        // terminate the string; Unicode stays byte-identical.
        assert_eq!(
            strip("{\"a\":\"}\\\" []\"}\ntrailing prose"),
            "{\"a\":\"}\\\" []\"}"
        );
        assert_eq!(
            strip("{\"k\":\"日本語\"}\nプロローグです"),
            "{\"k\":\"日本語\"}"
        );
        // Unterminated string: no clean end, document kept whole.
        assert_eq!(strip("{\"a\":\"unclosed"), "{\"a\":\"unclosed");
    }

    #[test]
    fn test_strip_trailing_content_stray_closers() {
        // Stray closers drive the counts negative (i64, no underflow panic);
        // the document is kept unchanged.
        assert_eq!(strip("}"), "}");
        assert_eq!(strip("x]"), "x]");
    }

    #[test]
    fn test_strip_trailing_content_truncated_kept() {
        // Truncated document (no closing brace): nothing is stripped and
        // every byte is preserved.
        let truncated = "{\"a\":[1,2,{\"b\":\"three\"}";
        assert_eq!(strip(truncated), truncated);
    }

    #[test]
    fn test_strip_trailing_content_idempotent() {
        let once = strip("{\"a\":1, } note: this was fixed elsewhere");
        assert_eq!(strip(&once), once);
    }

    #[test]
    fn test_add_missing_quotes_strips_pre_colon_whitespace() {
        // Regression: the `\s*` between key and colon is consumed by the
        // regex arm and must not end up inside the quoted key.
        assert_eq!(add_missing_quotes("{ key : 1}"), "{\"key\": 1}");
        assert_eq!(add_missing_quotes("{ key: 1}"), "{\"key\": 1}");
        assert_eq!(
            add_missing_quotes("[0, {a\t: 2}]"),
            "[0, {\"a\": 2}]"
        );
        // Already-quoted keys must stay byte-identical (idempotence).
        assert_eq!(add_missing_quotes("{\"key\": 1}"), "{\"key\": 1}");
    }

    #[test]
    fn test_json_repairer_creation() {
        let repairer = JsonRepairer::new();
        assert!(!repairer.inner.strategies().is_empty());
    }

    #[test]
    fn test_json_repairer_default() {
        let repairer = JsonRepairer::default();
        assert!(!repairer.inner.strategies().is_empty());
    }

    #[test]
    fn test_json_confidence_valid() {
        let repairer = JsonRepairer::new();
        let confidence = repairer.confidence(r#"{"key": "value"}"#);
        assert_eq!(confidence, 1.0);
    }

    #[test]
    fn test_json_confidence_invalid() {
        let repairer = JsonRepairer::new();
        let confidence = repairer.confidence(r#"{"key": value}"#);
        assert!(confidence < 1.0);
        assert!(confidence > 0.0);
    }

    #[test]
    fn test_json_needs_repair() {
        let repairer = JsonRepairer::new();
        assert!(!repairer.needs_repair(r#"{"key": "value"}"#));
        assert!(repairer.needs_repair(r#"{"key": "value",}"#));
    }

    #[test]
    fn test_strip_js_comments() {
        let strategy = StripJsCommentsStrategy;
        // Single-line comment
        let input = r#"{"key": "value", // comment\n}"#;
        let result = strategy.apply(input).unwrap();
        assert!(!result.contains("//"));
        assert!(result.contains("value"));

        // Multi-line comment
        let input2 = r#"{"key": "value", /* multi-line
        comment */}"#;
        let result2 = strategy.apply(input2).unwrap();
        assert!(!result2.contains("/*"));

        // Comment in string should be preserved
        let input3 = r#"{"text": "not a // comment"}"#;
        let result3 = strategy.apply(input3).unwrap();
        assert!(result3.contains("//"));
    }

    #[test]
    fn test_json_with_js_comments_repair() {
        let mut repairer = JsonRepairer::new();
        let input = r#"{"key": "value", // this is a comment
        "another": "field" /* multi-line */}"#;
        let result = repairer.repair(input).unwrap();
        assert!(result.contains("key"));
        assert!(result.contains("value"));
        assert!(!result.contains("//"));
        assert!(!result.contains("/*"));
    }

    #[test]
    fn test_strip_js_comments_edge_cases() {
        let strategy = StripJsCommentsStrategy;

        // Comment at the start
        let input1 = r#"// comment at start
{"key": "value"}"#;
        let result1 = strategy.apply(input1).unwrap();
        assert!(!result1.contains("//"));
        assert!(result1.contains("key"));

        // Multiple single-line comments
        let input2 = r#"{"a": 1, // comment 1
"b": 2, // comment 2
"c": 3}"#;
        let result2 = strategy.apply(input2).unwrap();
        assert_eq!(result2.matches("//").count(), 0);

        // Comment with special characters
        let input3 = r#"{"key": "value", // comment with @#$%^&*()
}"#;
        let result3 = strategy.apply(input3).unwrap();
        assert!(!result3.contains("//"));

        // Empty comment
        let input4 = r#"{"key": "value", /**/}"#;
        let result4 = strategy.apply(input4).unwrap();
        assert!(!result4.contains("/*"));

        // Multi-line comment spanning multiple lines
        let input5 = r#"{
  "key": "value", /* this is a
  multi-line comment */"another": "field"}"#;
        let result5 = strategy.apply(input5).unwrap();
        assert!(!result5.contains("/*"));
        assert!(result5.contains("another"));

        // Comment with escaped quotes in string (should preserve)
        let input6 = r#"{"text": "not // a comment", "quote": "\"test\""}"#;
        let result6 = strategy.apply(input6).unwrap();
        assert!(result6.contains("//"));
        assert!(result6.contains("\\\"test\\\""));
    }

    #[test]
    fn test_json_with_various_comment_styles() {
        let mut repairer = JsonRepairer::new();

        // Real-world JSON with JS-style comments
        let input = r#"{
  // Configuration settings
  "apiVersion": "v1",
  "kind": "Config", /* Config kind */
  "metadata": {
    "name": "test-config", // Config name
    "namespace": "default"
  },
  // Data section
  "data": {
    "key": "value", /* Data key */
    "number": 42 // Answer to everything
  }
}"#;

        let result = repairer.repair(input).unwrap();
        assert!(result.contains("apiVersion"));
        assert!(result.contains("Config"));
        assert!(result.contains("test-config"));
        assert!(result.contains("data"));
        assert!(result.contains("key"));
        assert!(!result.contains("//"));
        assert!(!result.contains("/*"));

        // Verify it's valid JSON
        assert!(crate::json_util::is_valid_json(&result));
    }

    #[test]
    fn test_json_comments_preserve_string_content() {
        let mut repairer = JsonRepairer::new();

        // URLs with slashes should be preserved
        let input = r#"{"url": "https://example.com/path"}"#;
        let result = repairer.repair(input).unwrap();
        assert!(result.contains("https://"));

        // String with comment-like patterns
        let input2 = r#"{"text": "This is // not a comment", "code": "x = 1; // y = 2"}"#;
        let result2 = repairer.repair(input2).unwrap();
        assert!(result2.contains("This is // not"));
        assert!(result2.contains("x = 1; // y = 2"));

        // Note: Keys that start with // but are inside quotes are preserved
        // The StripJsCommentsStrategy correctly preserves content inside strings
        let input3 = r#"{"//comment": "remove me"}"#;
        let result3 = repairer.repair(input3).unwrap();
        // After AddMissingQuotesStrategy runs, the key gets quoted: "//comment" -> preserved
        // This is correct behavior - comments inside strings are preserved
        assert!(result3.contains(r#""//comment":"#));

        // However, actual line comments outside strings should be removed
        let input4 = r#"{"key": "value", // this is a real comment
        }"#;
        let result4 = repairer.repair(input4).unwrap();
        assert!(!result4.contains("// this is a real comment"));
    }

    #[test]
    fn test_json_comments_with_trailing_commas() {
        let mut repairer = JsonRepairer::new();

        // Combined issues: comments + trailing commas
        let input = r#"{
  "key1": "value1", // comment 1
  "key2": "value2", /* comment 2 */
  "key3": "value3",
}"#;

        let result = repairer.repair(input).unwrap();
        assert!(!result.contains("//"));
        assert!(!result.contains("/*"));
        assert!(!result.contains(",\n}"));
        assert!(result.contains("key1"));
        assert!(result.contains("key2"));
        assert!(result.contains("key3"));

        // Verify valid JSON
        assert!(crate::json_util::is_valid_json(&result));
    }

    #[test]
    fn test_smart_quotes_normalization() {
        let strategy = FixSmartQuotesStrategy;
        let input = "\u{201c}hello\u{201d}: \u{2018}world\u{2019}";
        let result = strategy.apply(input).unwrap();
        assert!(result.contains("\"hello\""));
        assert!(result.contains("'world'"));
        assert!(!result.contains('\u{201c}'));
        assert!(!result.contains('\u{201d}'));
    }

    #[test]
    fn test_smart_quotes_in_json_repair() {
        let mut repairer = JsonRepairer::new();
        let input = r#"{"name": "Alice \u201cBob\u201d"}"#;
        let result = repairer.repair(input).unwrap();
        assert!(!result.contains('\u{201c}'));
        assert!(!result.contains('\u{201d}'));
    }

    #[test]
    fn test_boolean_variants_yes_no() {
        let strategy = FixBooleanVariantsStrategy;
        let input = r#"{"enabled": yes, "disabled": no}"#;
        let result = strategy.apply(input).unwrap();
        assert!(result.contains("true"));
        assert!(result.contains("false"));
        assert!(!result.contains("yes"));
        assert!(!result.contains("no"));
    }

    #[test]
    fn test_boolean_variants_on_off() {
        let strategy = FixBooleanVariantsStrategy;
        let input = r#"{"power": on, "sleep": off}"#;
        let result = strategy.apply(input).unwrap();
        assert!(result.contains("true"));
        assert!(result.contains("false"));
    }

    #[test]
    fn test_boolean_variants_case_insensitive() {
        let strategy = FixBooleanVariantsStrategy;
        let input = r#"{"a": YES, "b": OFF}"#;
        let result = strategy.apply(input).unwrap();
        assert!(result.contains("true"));
        assert!(result.contains("false"));
    }

    #[test]
    fn test_extract_json_from_prose() {
        let strategy = ExtractJsonFromProseStrategy;
        let input = "Here is the result: {\"key\": \"value\"} as requested.";
        let result = strategy.apply(input).unwrap();
        assert!(result.starts_with('{'));
        assert!(result.ends_with('}'));
        assert!(!result.contains("Here is"));
        assert!(!result.contains("as requested"));
    }

    #[test]
    fn test_extract_json_array_from_prose() {
        let strategy = ExtractJsonFromProseStrategy;
        let input = "Sure! [1, 2, 3] is the array.";
        let result = strategy.apply(input).unwrap();
        assert!(result.starts_with('['));
        assert!(result.ends_with(']'));
    }

    #[test]
    fn test_extract_json_no_prose() {
        let strategy = ExtractJsonFromProseStrategy;
        let input = r#"{"key": "value"}"#;
        let result = strategy.apply(input).unwrap();
        assert_eq!(result, input);
    }

    #[test]
    fn test_extract_json_nested_from_prose() {
        let strategy = ExtractJsonFromProseStrategy;
        let input = "Output: {\"a\": {\"b\": [1, 2]}} done.";
        let result = strategy.apply(input).unwrap();
        assert!(result.starts_with('{'));
        assert!(result.ends_with('}'));
        assert!(result.contains("\"b\""));
    }
}
