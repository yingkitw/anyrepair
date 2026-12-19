//! YAML repair functionality

use std::borrow::Cow;

use crate::error::Result;
use crate::pattern::replace_single_quotes;
use crate::traits::{Repair, RepairStrategy, Validator};

/// Match `^(\s*)([a-zA-Z_][a-zA-Z0-9_]*)\s+([^:].*)$` against a single line.
///
/// Returns `(indent, key, rest)` on success. Used to add a missing colon
/// between a key and its value.
fn match_missing_colons(line: &str) -> Option<(String, String, String)> {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut j = 0;
    // (\s*)
    let indent_start = j;
    while j < n && chars[j].is_whitespace() {
        j += 1;
    }
    let indent: String = chars[indent_start..j].iter().collect();
    // ([a-zA-Z_][a-zA-Z0-9_]*)
    if j >= n || !(chars[j].is_ascii_alphabetic() || chars[j] == '_') {
        return None;
    }
    let key_start = j;
    j += 1;
    while j < n && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
        j += 1;
    }
    let key: String = chars[key_start..j].iter().collect();
    // \s+ (at least one whitespace)
    let ws_start = j;
    while j < n && chars[j].is_whitespace() {
        j += 1;
    }
    if j == ws_start {
        return None;
    }
    // ([^:].*)  — first char must not be ':', then the rest of the line.
    if j >= n || chars[j] == ':' {
        return None;
    }
    let rest: String = chars[j..].iter().collect();
    Some((indent, key, rest))
}

/// True for YAML document separators: `---` / `...` (optionally with
/// trailing content on the same line).
fn is_yaml_separator(trimmed: &str) -> bool {
    trimmed == "---"
        || trimmed == "..."
        || trimmed.starts_with("--- ")
        || trimmed.starts_with("... ")
}

/// Match `^\s*-\s*(.+)$` against a single line.
///
/// Returns the content after the list marker. Document separators (`---` /
/// `...`) are NOT list items.
fn match_list_item(line: &str) -> Option<String> {
    if is_yaml_separator(line.trim()) {
        return None;
    }
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut j = 0;
    while j < n && chars[j].is_whitespace() {
        j += 1;
    }
    if j >= n || chars[j] != '-' {
        return None;
    }
    j += 1;
    while j < n && chars[j].is_whitespace() {
        j += 1;
    }
    // (.+) — at least one char
    if j >= n {
        return None;
    }
    let content: String = chars[j..].iter().collect();
    Some(content)
}

/// YAML repairer that can fix common YAML issues
///
/// Uses trait-based composition with GenericRepairer for better modularity
pub struct YamlRepairer {
    pub inner: crate::repairer_base::GenericRepairer,
}

impl YamlRepairer {
    /// Create a new YAML repairer
    pub fn new() -> Self {
        let strategies: Vec<Box<dyn RepairStrategy>> = vec![
            Box::new(FixIndentationStrategy),
            Box::new(AddMissingColonsStrategy),
            Box::new(FixListFormattingStrategy),
            Box::new(AddDocumentSeparatorStrategy),
            Box::new(FixQuotedStringsStrategy),
            Box::new(ComplexStructureStrategy),
        ];

        let validator: Box<dyn Validator> = Box::new(YamlValidator);
        let inner = crate::repairer_base::GenericRepairer::new(validator, strategies);

        Self { inner }
    }
}

impl Default for YamlRepairer {
    fn default() -> Self {
        Self::new()
    }
}

impl Repair for YamlRepairer {
    fn repair(&mut self, content: &str) -> Result<String> {
        self.inner.repair(content)
    }

    fn needs_repair(&self, content: &str) -> bool {
        self.inner.needs_repair(content)
    }

    fn confidence(&self, content: &str) -> f64 {
        if self.inner.validator().is_valid(content) {
            return 1.0;
        }

        // Calculate confidence based on YAML-like patterns
        let mut score: f64 = 0.0;

        // Check for key-value pairs with colons
        if content.contains(':') {
            score += 0.3;
        }

        // Check for proper indentation patterns
        let lines: Vec<&str> = content.lines().collect();
        let mut has_consistent_indentation = true;
        let mut last_indent = 0;
        let mut has_content = false;

        for line in &lines {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            has_content = true;

            let indent = line.chars().take_while(|c| c.is_whitespace()).count();
            if last_indent > 0 && indent != last_indent && indent != last_indent + 2 {
                has_consistent_indentation = false;
                break;
            }
            last_indent = indent;
        }

        if has_consistent_indentation && has_content {
            score += 0.3;
        }

        // Check for list indicators
        if content.contains('-') {
            score += 0.2;
        }

        // Check for document separator
        if content.contains("---") {
            score += 0.1;
        }

        // Check for quoted strings
        if content.contains('"') || content.contains("'") {
            score += 0.1;
        }

        score.min(1.0_f64)
    }
}

/// YAML validator
pub struct YamlValidator;

impl Validator for YamlValidator {
    fn is_valid(&self, content: &str) -> bool {
        yaml_structure_valid(content)
    }

    fn validate(&self, content: &str) -> Vec<String> {
        if yaml_structure_valid(content) {
            vec![]
        } else {
            vec!["YAML structure validation failed".to_string()]
        }
    }
}

fn yaml_structure_valid(content: &str) -> bool {
    if content.trim().is_empty() {
        return false;
    }

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if !trimmed.starts_with('-')
            && !trimmed.starts_with('[')
            && !trimmed.starts_with('{')
            && !trimmed.contains(':')
            && trimmed.contains(' ')
        {
            return false;
        }
    }

    true
}

/// Strategy to fix indentation issues
struct FixIndentationStrategy;

impl RepairStrategy for FixIndentationStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let lines: Vec<&str> = content.lines().collect();
        let mut result = Vec::<String>::new();
        let mut indent_stack = vec![0usize];
        let mut last_item_indent: Option<usize> = None;

        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() || is_yaml_separator(trimmed) || trimmed.starts_with('#') {
                // Blank lines, document separators (`---`/`...`), and comment
                // lines carry no block structure: pass through untouched.
                result.push(line.to_string());
                continue;
            }

            let line_indent = line.len() - line.trim_start().len();
            // A shallower line closes the blocks opened above it (the old
            // model never popped, so the stack grew monotonically and every
            // repair pass re-indented the document deeper — non-convergent).
            while indent_stack.last().copied().unwrap_or(0) > line_indent {
                indent_stack.pop();
            }
            let base_indent = indent_stack.last().copied().unwrap_or(0);

            let expected_indent = if trimmed.starts_with('-') {
                // List item: at its parent key's block indent.
                last_item_indent = Some(base_indent);
                base_indent
            } else if let Some(item_indent) = last_item_indent.filter(|&l| line_indent > l) {
                // Continuation of a list item (`- name: api` / `  port: 80`):
                // keys of the item's map live one level under the marker.
                last_item_indent = None;
                item_indent + 2
            } else {
                last_item_indent = None;
                base_indent
            };

            // NOTE: colon injection (`key value` → `key: value`) deliberately
            // does NOT happen here — `AddMissingColonsStrategy` (priority 4)
            // owns that job with a stricter key match. Injecting here too
            // corrupted comments (`# note text` → `#: note text`) and list
            // items (`- a b` → `- a: b`).
            result.push(format!("{}{}", " ".repeat(expected_indent), trimmed));

            if trimmed.ends_with(':') {
                // Block opener (`key:`): its children live one level deeper.
                indent_stack.push(expected_indent + 2);
            }
        }

        Ok(Cow::Owned(result.join("\n")))
    }

    fn priority(&self) -> u8 {
        5
    }

    fn name(&self) -> &str {
        "FixIndentationStrategy"
    }
}

/// Strategy to add missing colons
struct AddMissingColonsStrategy;

impl RepairStrategy for AddMissingColonsStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let lines: Vec<&str> = content.lines().collect();
        let mut result = Vec::new();

        for (i, line) in lines.iter().enumerate() {
            if let Some((indent, key, rest)) = match_missing_colons(line) {
                result.push(format!("{}{}: {}", indent, key, rest));
                continue;
            }
            // Bare key line whose next non-empty line is a list item:
            // `list\n- a` → `list:\n- a` (the sequence becomes the value).
            // `key`/`rest` colons are handled above; this is the no-rest form.
            let trimmed = line.trim();
            let is_bare_key = !trimmed.is_empty()
                && !is_yaml_separator(trimmed)
                && !trimmed.starts_with('#')
                && !trimmed.contains(':')
                && trimmed
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && trimmed
                    .chars()
                    .skip(1)
                    .all(|c| c.is_ascii_alphanumeric() || c == '_');
            let next_is_list = lines[i + 1..]
                .iter()
                .find(|l| !l.trim().is_empty())
                .is_some_and(|l| l.trim_start().starts_with('-') && !is_yaml_separator(l.trim()));
            if is_bare_key && next_is_list {
                let indent = &line[..line.len() - line.trim_start().len()];
                result.push(format!("{}{}:", indent, trimmed));
            } else {
                result.push(line.to_string());
            }
        }

        Ok(Cow::Owned(result.join("\n")))
    }

    fn priority(&self) -> u8 {
        4
    }

    fn name(&self) -> &str {
        "AddMissingColonsStrategy"
    }
}

/// Strategy to fix list formatting
struct FixListFormattingStrategy;

impl RepairStrategy for FixListFormattingStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let lines: Vec<&str> = content.lines().collect();
        let mut result = Vec::new();

        for line in lines {
            // Preserve the line's own indentation — normalizing `-  a` to
            // `- a` must not de-indent list items relative to their parent
            // (the old `format!("- {}", ...)` flattened every item to col 0).
            let indent = &line[..line.len() - line.trim_start().len()];
            if let Some(content) = match_list_item(line) {
                result.push(format!("{}- {}", indent, content));
            } else {
                result.push(line.to_string());
            }
        }

        Ok(Cow::Owned(result.join("\n")))
    }

    fn priority(&self) -> u8 {
        3
    }

    fn name(&self) -> &str {
        "FixListFormattingStrategy"
    }
}

/// Strategy to add document separator
struct AddDocumentSeparatorStrategy;

impl RepairStrategy for AddDocumentSeparatorStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let trimmed = content.trim();
        if !trimmed.starts_with("---") {
            Ok(Cow::Owned(format!("---\n{}", trimmed)))
        } else {
            Ok(Cow::Owned(trimmed.to_string()))
        }
    }

    fn priority(&self) -> u8 {
        2
    }

    fn name(&self) -> &str {
        "AddDocumentSeparatorStrategy"
    }
}

/// Strategy to fix quoted strings
struct FixQuotedStringsStrategy;

impl RepairStrategy for FixQuotedStringsStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        // Convert single quotes to double quotes
        Ok(Cow::Owned(replace_single_quotes(content)))
    }

    fn priority(&self) -> u8 {
        1
    }

    fn name(&self) -> &str {
        "FixQuotedStringsStrategy"
    }
}

/// Strategy for handling complex nested structures
struct ComplexStructureStrategy;

impl RepairStrategy for ComplexStructureStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let lines: Vec<&str> = content.lines().collect();
        let mut result = Vec::new();
        let mut in_multiline_string = false;
        let mut multiline_indent = 0;

        for line in lines.iter() {
            if line.trim().is_empty() || line.starts_with('#') {
                result.push(line.to_string());
                continue;
            }

            let trimmed = line.trim();

            // Handle multiline strings
            if trimmed.starts_with('|') || trimmed.starts_with('>') {
                in_multiline_string = true;
                multiline_indent = line.chars().take_while(|c| c.is_whitespace()).count();
                result.push(line.to_string());
                continue;
            }

            if in_multiline_string {
                let line_indent = line.chars().take_while(|c| c.is_whitespace()).count();
                if line_indent > multiline_indent || line.trim().is_empty() {
                    result.push(line.to_string());
                    continue;
                } else {
                    in_multiline_string = false;
                }
            }

            // Fix nested object/array structures
            let indent = &line[..line.len() - line.trim_start().len()];
            if trimmed.starts_with('-') && trimmed.contains(':') {
                // List item with key-value pair. The marker `-` belongs to the
                // item, not the key: `- name: api` must stay `- name: api`
                // (the old format!("- {}", key) prepended a SECOND dash).
                let parts: Vec<&str> = trimmed.splitn(2, ':').collect();
                if parts.len() == 2 {
                    let key = parts[0].trim();
                    let key = key.strip_prefix("-").unwrap_or(key).trim();
                    let value = parts[1].trim();
                    let fixed = format!("{}- {}: {}", indent, key, value);
                    result.push(fixed);
                } else {
                    result.push(line.to_string());
                }
            } else if trimmed.contains(':') && !trimmed.ends_with(':') {
                // Key-value pair
                let parts: Vec<&str> = trimmed.splitn(2, ':').collect();
                if parts.len() == 2 {
                    let key = parts[0].trim();
                    let value = parts[1].trim();
                    if value.is_empty() {
                        // Key with no value - might be a parent object
                        result.push(line.to_string());
                    } else {
                        let fixed = format!("{}{}: {}", indent, key, value);
                        result.push(fixed);
                    }
                } else {
                    result.push(line.to_string());
                }
            } else {
                result.push(line.to_string());
            }
        }

        Ok(Cow::Owned(result.join("\n")))
    }

    fn priority(&self) -> u8 {
        5
    }

    fn name(&self) -> &str {
        "ComplexStructureStrategy"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::Repair;

    #[test]
    fn test_comment_not_colon_injected() {
        // Regression: `# note text` was rewritten to `#: note text`.
        let mut r = YamlRepairer::new();
        let out = r
            .repair("# my comment\nname test\nage 30\n")
            .unwrap();
        assert!(out.contains("# my comment"));
        assert!(!out.contains("#:"));
        assert!(out.contains("name: test"));
    }

    #[test]
    fn test_list_items_not_colon_injected() {
        // Regression: `- a b` was rewritten to `- a: b`.
        let mut r = YamlRepairer::new();
        let out = r.repair("items\n- a b\n- c\n").unwrap();
        assert!(out.contains("- a b"));
        assert!(out.contains("- c"));
        assert!(!out.contains("- a: b"));
    }

    #[test]
    fn test_list_item_key_keeps_single_dash() {
        // Regression: `- name: John` was rewritten to `- - name: John`.
        let mut r = YamlRepairer::new();
        let out = r
            .repair("users:\n  - name: John\n    age: 30\n  - name: Bob\n  -\n")
            .unwrap();
        assert!(out.contains("- name: John"));
        assert!(!out.contains("- - name"));
        // Continuation keys of an item keep their deeper indent.
        assert!(out.contains("    age: 30"));
    }

    #[test]
    fn test_separator_not_list_item() {
        // `---` must not become `- --`.
        let mut r = YamlRepairer::new();
        let out = r
            .repair("---\nname test\nlist\n- a\n")
            .unwrap();
        assert!(out.contains("---"));
        assert!(!out.contains("- --"));
    }

    #[test]
    fn test_bare_key_before_list_gets_colon() {
        let mut r = YamlRepairer::new();
        let out = r
            .repair("name test\nlist\n  - a\n\t- b\nvalue:\n  - 1\n  -2\n")
            .unwrap();
        // `list` (bare) followed by items becomes a mapping key.
        assert!(out.contains("list:"));
        assert!(out.contains("- b"));
        assert!(out.contains("- 2"));
        // Idempotent: repairing the repair changes nothing further.
        let twice = r.repair(&out).unwrap();
        assert_eq!(out, twice);
    }

    #[test]
    fn test_zigzag_children_normalized() {
        // Sibling children of one parent all land at the parent's +2.
        // (`broken value` makes the doc invalid so the pipeline actually runs.)
        let mut r = YamlRepairer::new();
        let out = r
            .repair(
                "database:\n    host: localhost\n  port: 3306\n    name: myapp\n  username: admin\nbroken value\n",
            )
            .unwrap();
        assert!(out.contains("\n  host: localhost"));
        assert!(out.contains("\n  port: 3306"));
        assert!(out.contains("\n  username: admin"));
        assert!(out.contains("broken: value"));
    }

    #[test]
    fn test_valid_list_of_maps_unchanged() {
        let mut r = YamlRepairer::new();
        let input = "users:\n  - name: John\n    age: 30\n  - name: Jane\n    age: 25\n";
        // repair() trims the input before returning it (validator early-return).
        let out = r.repair(input).unwrap();
        assert_eq!(out, input.trim_end());
    }
}
