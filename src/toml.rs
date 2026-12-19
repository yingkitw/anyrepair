//! TOML repair module

use std::borrow::Cow;

use crate::error::Result;
use crate::traits::{Repair, RepairStrategy, Validator};

/// Effective end index for a `^...$` match: the end of the string, or just
/// before a single trailing newline (which regex `$` treats as the end).
fn effective_end(chars: &[char]) -> usize {
    let n = chars.len();
    if n > 0 && chars[n - 1] == '\n' {
        n - 1
    } else {
        n
    }
}

/// Consume `[a-zA-Z_][a-zA-Z0-9_]*` at `pos` (capped at `end`). Returns the
/// identifier and advances `pos`, or returns `None` without advancing.
fn eat_ident(chars: &[char], pos: &mut usize, end: usize) -> Option<String> {
    if *pos >= end {
        return None;
    }
    let c = chars[*pos];
    if !(c.is_ascii_alphabetic() || c == '_') {
        return None;
    }
    let start = *pos;
    *pos += 1;
    while *pos < end && (chars[*pos].is_ascii_alphanumeric() || chars[*pos] == '_') {
        *pos += 1;
    }
    Some(chars[start..*pos].iter().collect())
}

/// Consume `\s*` (whitespace, including newlines) up to `end`.
fn eat_ws(chars: &[char], pos: &mut usize, end: usize) {
    while *pos < end && chars[*pos].is_whitespace() {
        *pos += 1;
    }
}

/// Apply a line-anchored transform to every line of the content. The TOML
/// fixers match `^...$`; driving them per line makes them work on real
/// multi-line documents instead of only single-line content.
fn apply_per_line(content: &str, f: impl Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(content.len());
    for (i, line) in content.lines().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&f(line));
    }
    out
}

/// `^(\s*)([a-zA-Z_][a-zA-Z0-9_]*)\s*=\s*([^"'\s].*[^"'\s])\s*$` → `indent + key + " = \"" + value + "\""`
fn fix_toml_missing_quotes(content: &str) -> String {
    let chars: Vec<char> = content.chars().collect();
    let n = chars.len();
    let eff_end = effective_end(&chars);
    let mut pos = 0;
    eat_ws(&chars, &mut pos, eff_end);
    let indent: String = chars[..pos].iter().collect();
    let key = match eat_ident(&chars, &mut pos, eff_end) {
        Some(k) => k,
        None => return content.to_string(),
    };
    eat_ws(&chars, &mut pos, eff_end);
    if pos >= eff_end || chars[pos] != '=' {
        return content.to_string();
    }
    pos += 1;
    eat_ws(&chars, &mut pos, eff_end);
    let vchar = |c: char| c != '"' && c != '\'' && !c.is_whitespace();
    if pos >= eff_end || !vchar(chars[pos]) {
        return content.to_string();
    }
    let value_start = pos;
    // `.*` cannot cross a newline; the value's line must be the last line.
    let mut line_end = pos;
    while line_end < eff_end && chars[line_end] != '\n' {
        line_end += 1;
    }
    if line_end != eff_end {
        return content.to_string();
    }
    // Trim trailing whitespace; the last char must be a non-quote, non-ws char.
    let mut value_end = line_end;
    while value_end > value_start && chars[value_end - 1].is_whitespace() {
        value_end -= 1;
    }
    if value_end == value_start || !vchar(chars[value_end - 1]) {
        return content.to_string();
    }
    let value: String = chars[value_start..value_end].iter().collect();
    // Values that are already legal bare TOML must not gain quotes:
    // numbers, booleans, arrays (`[...]`), and inline tables (`{...}`).
    // This mirrors the validator's own value rules so repair output passes it.
    if value.starts_with('[')
        || value.starts_with('{')
        || value.parse::<i64>().is_ok()
        || value.parse::<f64>().is_ok()
        || value == "true"
        || value == "false"
    {
        return content.to_string();
    }
    let mut out = format!("{}{} = \"{}\"", indent, key, value);
    if eff_end < n {
        out.push('\n');
    }
    out
}

/// True if `key` is a legal bare (possibly dotted) TOML key:
/// `[A-Za-z0-9_-]+(\.[A-Za-z0-9_-]+)*`.
fn is_bare_toml_key(key: &str) -> bool {
    !key.is_empty()
        && key.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
}

/// Quote a key that is not a legal bare TOML key
/// (`key with space = "v"` → `"key with space" = "v"`).
/// Comment, table, and empty lines pass through untouched.
fn fix_toml_bare_keys(line: &str) -> String {
    let trimmed = line.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
        return line.to_string();
    }
    let Some(eq) = trimmed.find('=') else {
        return line.to_string();
    };
    let key = trimmed[..eq].trim_end();
    if key.is_empty()
        || key.starts_with('"')
        || key.starts_with('\'')
        || is_bare_toml_key(key)
    {
        return line.to_string();
    }
    let indent_len = line.len() - trimmed.len();
    let mut out = String::with_capacity(line.len() + 4);
    out.push_str(&line[..indent_len]);
    out.push('"');
    out.push_str(key);
    out.push_str("\" = ");
    out.push_str(trimmed[eq + 1..].trim_start());
    out
}

/// Remove a trailing comma directly before a closing `]`
/// (`[1, 2, 3,]` → `[1, 2, 3]`, also with whitespace: `[1, 2, ]`).
/// Quote-aware: `,]` inside a quoted scalar is left verbatim.
fn fix_toml_malformed_arrays(content: &str) -> String {
    let bytes = content.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    while i < n {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            // Quoted scalar: emit verbatim (double quotes honor `\\` escapes).
            out.push(b as char);
            i += 1;
            while i < n {
                let c = bytes[i];
                out.push(c as char);
                i += 1;
                if c == b'\\' && b == b'"' && i < n {
                    out.push(bytes[i] as char);
                    i += 1;
                } else if c == b {
                    break;
                }
            }
            continue;
        }
        if b == b',' {
            // Trailing comma: `,(\s*)]` — drop the comma and the whitespace.
            let mut j = i + 1;
            while j < n && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < n && bytes[j] == b']' {
                i = j;
                continue;
            }
        }
        out.push(b as char);
        i += 1;
    }
    out
}

/// `^(\s*)\[([^]]+)\]\s*$` → `indent + "[" + name + "]"` (trims trailing whitespace after `]`).
fn fix_toml_malformed_tables(content: &str) -> String {
    let chars: Vec<char> = content.chars().collect();
    let n = chars.len();
    let eff_end = effective_end(&chars);
    let mut pos = 0;
    eat_ws(&chars, &mut pos, eff_end);
    let indent: String = chars[..pos].iter().collect();
    if pos >= eff_end || chars[pos] != '[' {
        return content.to_string();
    }
    pos += 1;
    // [^]]+ (one or more chars that are not ']')
    let name_start = pos;
    while pos < eff_end && chars[pos] != ']' {
        pos += 1;
    }
    // `[server` — the name ran to end-of-line without its closing `]`.
    // Truncated table headers are common LLM truncation damage. Guard
    // against multiline-array continuation lines (`[1, 2,`) and truncated
    // array-of-tables headers (`[[products`): those must not gain a `]`.
    if pos == name_start || pos >= eff_end {
        let name: String = chars[name_start..pos].iter().collect();
        let table_like = pos > name_start
            && !name.contains(',')
            && !name.contains('[')
            && !name.contains('=');
        if table_like {
            return format!("{}[{}]", indent, name);
        }
        return content.to_string();
    }
    if chars[pos] != ']' {
        return content.to_string();
    }
    let name: String = chars[name_start..pos].iter().collect();
    pos += 1; // consume ']'
    eat_ws(&chars, &mut pos, eff_end);
    if pos != eff_end {
        return content.to_string();
    }
    let mut out = format!("{}[{}]", indent, name);
    if eff_end < n {
        out.push('\n');
    }
    out
}

/// `^(\s*)([a-zA-Z_][a-zA-Z0-9_]*)\s*=\s*'([^']*)'\s*$` → `indent + key + " = \"" + value + "\""`
fn fix_toml_malformed_strings(content: &str) -> String {
    let chars: Vec<char> = content.chars().collect();
    let n = chars.len();
    let eff_end = effective_end(&chars);
    let mut pos = 0;
    eat_ws(&chars, &mut pos, eff_end);
    let indent: String = chars[..pos].iter().collect();
    let key = match eat_ident(&chars, &mut pos, eff_end) {
        Some(k) => k,
        None => return content.to_string(),
    };
    eat_ws(&chars, &mut pos, eff_end);
    if pos >= eff_end || chars[pos] != '=' {
        return content.to_string();
    }
    pos += 1;
    eat_ws(&chars, &mut pos, eff_end);
    if pos >= eff_end || chars[pos] != '\'' {
        return content.to_string();
    }
    pos += 1;
    // [^']* (zero or more non-' chars)
    let value_start = pos;
    while pos < eff_end && chars[pos] != '\'' {
        pos += 1;
    }
    if pos >= eff_end || chars[pos] != '\'' {
        return content.to_string();
    }
    let value: String = chars[value_start..pos].iter().collect();
    pos += 1; // consume closing '
    eat_ws(&chars, &mut pos, eff_end);
    if pos != eff_end {
        return content.to_string();
    }
    let mut out = format!("{}{} = \"{}\"", indent, key, value);
    if eff_end < n {
        out.push('\n');
    }
    out
}

/// `^(\s*)([a-zA-Z_][a-zA-Z0-9_]*)\s*=\s*(\d+\.\d*\.\d+)` → `indent + key + " = " + fixed`
/// (prefix match; `fixed` collapses `..` into `.`).
fn fix_toml_malformed_numbers(content: &str) -> String {
    let chars: Vec<char> = content.chars().collect();
    let n = chars.len();
    let mut pos = 0;
    eat_ws(&chars, &mut pos, n);
    let indent: String = chars[..pos].iter().collect();
    let key = match eat_ident(&chars, &mut pos, n) {
        Some(k) => k,
        None => return content.to_string(),
    };
    eat_ws(&chars, &mut pos, n);
    if pos >= n || chars[pos] != '=' {
        return content.to_string();
    }
    pos += 1;
    eat_ws(&chars, &mut pos, n);
    let num_start = pos;
    // \d+
    let d1 = pos;
    while pos < n && chars[pos].is_ascii_digit() {
        pos += 1;
    }
    if pos == d1 {
        return content.to_string();
    }
    if pos >= n || chars[pos] != '.' {
        return content.to_string();
    }
    pos += 1;
    // \d*
    while pos < n && chars[pos].is_ascii_digit() {
        pos += 1;
    }
    if pos >= n || chars[pos] != '.' {
        return content.to_string();
    }
    pos += 1;
    // \d+
    let d3 = pos;
    while pos < n && chars[pos].is_ascii_digit() {
        pos += 1;
    }
    if pos == d3 {
        return content.to_string();
    }
    let number: String = chars[num_start..pos].iter().collect();
    let fixed = number.replace("..", ".");
    let mut out = format!("{}{} = {}", indent, key, fixed);
    out.push_str(&chars[pos..].iter().collect::<String>());
    out
}

/// `^(\s*)([a-zA-Z_][a-zA-Z0-9_]*)\s*=\s*(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})` → `indent + key + " = \"" + date + "\""`
/// (prefix match).
fn fix_toml_malformed_dates(content: &str) -> String {
    let chars: Vec<char> = content.chars().collect();
    let n = chars.len();
    let mut pos = 0;
    eat_ws(&chars, &mut pos, n);
    let indent: String = chars[..pos].iter().collect();
    let key = match eat_ident(&chars, &mut pos, n) {
        Some(k) => k,
        None => return content.to_string(),
    };
    eat_ws(&chars, &mut pos, n);
    if pos >= n || chars[pos] != '=' {
        return content.to_string();
    }
    pos += 1;
    eat_ws(&chars, &mut pos, n);
    let date_start = pos;
    // \d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}
    if !eat_n_digits_then(&chars, &mut pos, n, 4, '-')
        || !eat_n_digits_then(&chars, &mut pos, n, 2, '-')
        || !eat_n_digits_then(&chars, &mut pos, n, 2, 'T')
        || !eat_n_digits_then(&chars, &mut pos, n, 2, ':')
        || !eat_n_digits_then(&chars, &mut pos, n, 2, ':')
        || !eat_n_digits(&chars, &mut pos, n, 2)
    {
        return content.to_string();
    }
    let date: String = chars[date_start..pos].iter().collect();
    let mut out = format!("{}{} = \"{}\"", indent, key, date);
    out.push_str(&chars[pos..].iter().collect::<String>());
    out
}

/// Consume exactly `count` ASCII digits then `sep` (if non-null). Returns false on mismatch.
fn eat_n_digits_then(chars: &[char], pos: &mut usize, n: usize, count: usize, sep: char) -> bool {
    if !eat_n_digits(chars, pos, n, count) {
        return false;
    }
    if *pos >= n || chars[*pos] != sep {
        return false;
    }
    *pos += 1;
    true
}

/// Consume exactly `count` ASCII digits.
fn eat_n_digits(chars: &[char], pos: &mut usize, n: usize, count: usize) -> bool {
    if *pos + count > n {
        return false;
    }
    for k in 0..count {
        if !chars[*pos + k].is_ascii_digit() {
            return false;
        }
    }
    *pos += count;
    true
}

/// TOML repairer that can fix common TOML issues
///
/// Uses trait-based composition with GenericRepairer for better modularity
pub struct TomlRepairer {
    pub inner: crate::repairer_base::GenericRepairer,
}

impl TomlRepairer {
    /// Create a new TOML repairer
    pub fn new() -> Self {
        let strategies: Vec<Box<dyn RepairStrategy>> = vec![
            Box::new(FixBareKeysStrategy),
            Box::new(FixMissingQuotesStrategy),
            Box::new(FixMalformedArraysStrategy),
            Box::new(FixMalformedTablesStrategy),
            Box::new(FixMalformedStringsStrategy),
            Box::new(FixMalformedNumbersStrategy),
            Box::new(FixMalformedDatesStrategy),
            Box::new(AddTableHeadersStrategy),
        ];

        let validator: Box<dyn Validator> = Box::new(TomlValidator);
        let inner = crate::repairer_base::GenericRepairer::new(validator, strategies);

        Self { inner }
    }
}

impl Default for TomlRepairer {
    fn default() -> Self {
        Self::new()
    }
}

impl Repair for TomlRepairer {
    fn repair(&mut self, content: &str) -> Result<String> {
        self.inner.repair(content)
    }

    fn needs_repair(&self, content: &str) -> bool {
        self.inner.needs_repair(content)
    }

    fn confidence(&self, content: &str) -> f64 {
        if content.trim().is_empty() {
            return 0.0;
        }

        // Calculate confidence based on TOML-like patterns
        let mut score: f64 = 0.0;

        // Check for table headers
        if content.contains('[') && content.contains(']') {
            score += 0.3;
        }

        // Check for key-value pairs
        if content.contains('=') {
            score += 0.3;
        }

        // Check for arrays
        if content.contains('[') && content.contains(',') {
            score += 0.2;
        }

        // Check for strings
        if content.contains('"') || content.contains("'") {
            score += 0.1;
        }

        // Check for numbers
        if content.chars().any(|c| c.is_ascii_digit()) {
            score += 0.1;
        }

        score.min(1.0)
    }
}

/// TOML validator
pub struct TomlValidator;

impl Validator for TomlValidator {
    fn is_valid(&self, content: &str) -> bool {
        toml_structure_valid(content)
    }

    fn validate(&self, content: &str) -> Vec<String> {
        if content.trim().is_empty() {
            return vec!["Empty TOML content".to_string()];
        }
        if toml_structure_valid(content) {
            vec![]
        } else {
            vec!["TOML structure validation failed".to_string()]
        }
    }
}

fn toml_structure_valid(content: &str) -> bool {
    if content.trim().is_empty() {
        return false;
    }

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if trimmed.starts_with('[') {
            // Table (or array-of-tables) header: must carry its closing `]`
            // (`[server` is truncated input, not a valid header).
            if !trimmed.contains(']') {
                return false;
            }
            continue;
        }

        if trimmed.contains('=') {
            let parts: Vec<&str> = trimmed.splitn(2, '=').collect();
            if parts.len() == 2 {
                let value = parts[1].trim();
                if !value.starts_with('"')
                    && !value.starts_with('\'')
                    && !value.starts_with('[')
                    && !value.starts_with('{')
                    && value.parse::<i64>().is_err()
                    && value.parse::<f64>().is_err()
                    && value != "true"
                    && value != "false"
                {
                    return false;
                }
            }
        }
    }

    true
}

/// Strategy to fix missing quotes around string values
struct FixMissingQuotesStrategy;

/// Strategy to quote keys that are not legal bare TOML keys
struct FixBareKeysStrategy;

impl RepairStrategy for FixBareKeysStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(apply_per_line(content, fix_toml_bare_keys)))
    }

    fn priority(&self) -> u8 {
        7
    }

    fn name(&self) -> &str {
        "FixBareKeysStrategy"
    }
}

impl RepairStrategy for FixMissingQuotesStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(apply_per_line(content, fix_toml_missing_quotes)))
    }

    fn priority(&self) -> u8 {
        6
    }

    fn name(&self) -> &str {
        "FixMissingQuotesStrategy"
    }
}

/// Strategy to fix malformed arrays
struct FixMalformedArraysStrategy;

impl RepairStrategy for FixMalformedArraysStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(apply_per_line(content, fix_toml_malformed_arrays)))
    }

    fn priority(&self) -> u8 {
        5
    }

    fn name(&self) -> &str {
        "FixMalformedArraysStrategy"
    }
}

/// Strategy to fix malformed table headers
struct FixMalformedTablesStrategy;

impl RepairStrategy for FixMalformedTablesStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(apply_per_line(content, fix_toml_malformed_tables)))
    }

    fn priority(&self) -> u8 {
        4
    }

    fn name(&self) -> &str {
        "FixMalformedTablesStrategy"
    }
}

/// Strategy to fix malformed strings
struct FixMalformedStringsStrategy;

impl RepairStrategy for FixMalformedStringsStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(apply_per_line(content, fix_toml_malformed_strings)))
    }

    fn priority(&self) -> u8 {
        3
    }

    fn name(&self) -> &str {
        "FixMalformedStringsStrategy"
    }
}

/// Strategy to fix malformed numbers
struct FixMalformedNumbersStrategy;

impl RepairStrategy for FixMalformedNumbersStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(apply_per_line(content, fix_toml_malformed_numbers)))
    }

    fn priority(&self) -> u8 {
        2
    }

    fn name(&self) -> &str {
        "FixMalformedNumbersStrategy"
    }
}

/// Strategy to fix malformed dates
struct FixMalformedDatesStrategy;

impl RepairStrategy for FixMalformedDatesStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(apply_per_line(content, fix_toml_malformed_dates)))
    }

    fn priority(&self) -> u8 {
        1
    }

    fn name(&self) -> &str {
        "FixMalformedDatesStrategy"
    }
}

/// Strategy to add table headers if missing
struct AddTableHeadersStrategy;

impl RepairStrategy for AddTableHeadersStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let lines: Vec<&str> = content.lines().collect();

        // Idempotency: if a table header already exists anywhere, the content
        // is not header-less — adding another [root] would never converge.
        if lines.iter().any(|l| l.trim().starts_with('[')) {
            return Ok(Cow::Borrowed(content));
        }

        let mut result = Vec::new();
        let mut inserted = false;

        for line in lines {
            let trimmed = line.trim();

            // Insert the root table header before the first key-value pair
            if !inserted && trimmed.contains('=') && !trimmed.starts_with('[') {
                result.push("[root]".to_string());
                inserted = true;
            }

            result.push(line.to_string());
        }

        Ok(Cow::Owned(result.join("\n")))
    }

    fn priority(&self) -> u8 {
        0
    }

    fn name(&self) -> &str {
        "AddTableHeadersStrategy"
    }
}
