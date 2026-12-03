//! Format detection heuristics
//!
//! This module contains all format-detection logic, separated from the
//! public API surface in `lib.rs` for better separation of concerns.

/// Result of format detection with a confidence score in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectionResult {
    /// Canonical format name (e.g. `"json"`, `"yaml"`).
    pub format: &'static str,
    /// Heuristic confidence that `format` is correct.
    pub confidence: f64,
}

/// Detect the format of the given content, returns None if unknown
pub fn detect_format(content: &str) -> Option<&'static str> {
    detect_format_with_confidence(content).map(|r| r.format)
}

/// Detect format and return a [`DetectionResult`] with confidence.
///
/// Confidence reflects how strong the matching heuristic is (not the
/// quality of the content). Ambiguous cases score lower.
pub fn detect_format_with_confidence(content: &str) -> Option<DetectionResult> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return None;
    }

    if is_json_like(trimmed) {
        let confidence = if (trimmed.starts_with('{') && trimmed.ends_with('}'))
            || (trimmed.starts_with('[') && trimmed.ends_with(']'))
        {
            0.95
        } else {
            0.75
        };
        return Some(DetectionResult {
            format: "json",
            confidence,
        });
    }
    if is_diff_like(trimmed) {
        // Diff before yaml/csv/ini — diff lines contain colons, commas, etc.
        return Some(DetectionResult {
            format: "diff",
            confidence: 0.9,
        });
    }
    if is_yaml_like(trimmed) {
        let confidence = if trimmed.contains("---") { 0.9 } else { 0.7 };
        return Some(DetectionResult {
            format: "yaml",
            confidence,
        });
    }
    if is_xml_like(trimmed) {
        let confidence = if trimmed.starts_with("<?xml") || trimmed.contains("</") {
            0.9
        } else {
            0.7
        };
        return Some(DetectionResult {
            format: "xml",
            confidence,
        });
    }
    if is_toml_like(trimmed) {
        let confidence = if trimmed.contains('[') && trimmed.contains('=') {
            0.85
        } else {
            0.7
        };
        return Some(DetectionResult {
            format: "toml",
            confidence,
        });
    }
    if is_csv_like(trimmed) {
        return Some(DetectionResult {
            format: "csv",
            confidence: 0.8,
        });
    }
    if is_env_like(trimmed) {
        return Some(DetectionResult {
            format: "env",
            confidence: 0.85,
        });
    }
    if is_properties_like(trimmed) {
        return Some(DetectionResult {
            format: "properties",
            confidence: 0.8,
        });
    }
    if is_ini_like(trimmed) {
        return Some(DetectionResult {
            format: "ini",
            confidence: 0.85,
        });
    }
    if is_markdown_like(trimmed) {
        let confidence = if trimmed.contains('#') || trimmed.contains("```") {
            0.8
        } else {
            0.6
        };
        return Some(DetectionResult {
            format: "markdown",
            confidence,
        });
    }
    None
}

/// All `is_*_like` helpers expect **outer** whitespace already trimmed (as `detect_format` does).
fn is_json_like(trimmed: &str) -> bool {
    (trimmed.starts_with('{') && (trimmed.ends_with('}') || trimmed.contains(':')))
        || trimmed == "[]"
        || (trimmed.starts_with('[') && (trimmed.contains(',') || trimmed.contains('"') || trimmed.contains('\'')))
}

fn is_yaml_like(trimmed: &str) -> bool {
    if trimmed.contains("---") {
        return true;
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return false;
    }
    trimmed.contains(":")
}

fn is_xml_like(trimmed: &str) -> bool {
    trimmed.starts_with("<?xml")
        || (trimmed.starts_with('<') && trimmed.contains('>') && !trimmed.starts_with('#'))
        || (trimmed.contains('<') && trimmed.contains('>') && trimmed.contains("</"))
}

fn is_toml_like(trimmed: &str) -> bool {
    if trimmed.starts_with('{') || trimmed.starts_with('<') || trimmed.starts_with('#') {
        return false;
    }
    // TOML-specific: quoted values, inline tables, array of tables,
    // or arrays (but not bare [section] which is ambiguous with INI)
    trimmed.lines().any(|line| {
        let line = line.trim();
        line.contains('"')
            || line.contains('\'')
            || line.contains('{')
            || line.contains("[[")
            || (line.contains('[') && line.contains(']') && !line.starts_with('['))
    })
}

fn is_csv_like(trimmed: &str) -> bool {
    if !trimmed.contains(',') {
        return false;
    }
    if trimmed.starts_with('{')
        || trimmed.starts_with('[')
        || trimmed.starts_with('<')
        || trimmed.starts_with('#')
        || trimmed.starts_with("<?xml")
    {
        return false;
    }
    trimmed.lines().count() > 1
}

fn is_ini_like(trimmed: &str) -> bool {
    // INI requires section headers [section]
    trimmed.starts_with('[') && trimmed.contains(']')
        || trimmed.lines().any(|line| {
            let line = line.trim();
            line.starts_with('[') && line.contains(']') && !line.contains(',')
        })
}

fn is_env_like(trimmed: &str) -> bool {
    if !trimmed.contains('=') {
        return false;
    }
    if trimmed.starts_with('[')
        || trimmed.starts_with('{')
        || trimmed.starts_with('<')
        || trimmed.starts_with("<?xml")
        || trimmed.contains(':')
        || trimmed.contains(',')
    {
        return false;
    }
    // Majority of key-value lines have all-uppercase keys with underscores
    let kv_lines: Vec<&str> = trimmed
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter(|l| l.contains('='))
        .collect();
    if kv_lines.is_empty() {
        return false;
    }
    let uppercase_count = kv_lines
        .iter()
        .filter(|l| {
            let key = l.split('=').next().unwrap().trim();
            !key.is_empty()
                && key.chars().all(|c| c.is_uppercase() || c == '_' || c.is_numeric())
        })
        .count();
    uppercase_count * 2 >= kv_lines.len()
}

fn is_properties_like(trimmed: &str) -> bool {
    if !trimmed.contains('=') {
        return false;
    }
    if trimmed.starts_with('[')
        || trimmed.starts_with('{')
        || trimmed.starts_with('<')
        || trimmed.starts_with("<?xml")
        || trimmed.contains(':')
        || trimmed.contains(',')
    {
        return false;
    }
    // Dot-separated keys or ! comments or generic key=value
    trimmed.lines().any(|line| {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            return false;
        }
        if line.starts_with('!') {
            return true;
        }
        if let Some(eq_pos) = line.find('=') {
            let key = line[..eq_pos].trim();
            !key.is_empty()
        } else {
            false
        }
    })
}

fn is_diff_like(trimmed: &str) -> bool {
    let lines: Vec<&str> = trimmed.lines().collect();

    // Check for hunk headers (@@ ... @@)
    if lines
        .iter()
        .any(|line| line.starts_with("@@") && line.matches("@@").count() >= 2)
    {
        return true;
    }

    // Check for paired file headers (--- a/... and +++ b/...)
    // Require both --- and +++ with a space after (not bare "---" which is YAML)
    let has_minus_header = lines
        .iter()
        .any(|line| line.starts_with("--- ") || line.starts_with("---\t"));
    let has_plus_header = lines
        .iter()
        .any(|line| line.starts_with("+++ ") || line.starts_with("+++\t"));
    if has_minus_header && has_plus_header {
        return true;
    }

    // Check for diff line prefixes (+, -, space) in multiple lines
    // Exclude bare "---"/"+++" (YAML separators) and "- item" (YAML lists)
    if lines.len() > 2 {
        let diff_line_count = lines
            .iter()
            .filter(|line| {
                let l = line.trim();
                if l == "---" || l == "+++" {
                    return false;
                }
                // YAML list items start with "- " followed by content
                if l.starts_with("- ")
                    && l.chars().nth(2).is_some_and(|c| c.is_alphanumeric())
                {
                    return false;
                }
                // `l` is trimmed, so ' ' context markers never survive here
                l.starts_with('+') || l.starts_with('-')
            })
            .count();
        if diff_line_count as f64 / lines.len() as f64 > 0.5 {
            return true;
        }
    }
    false
}

fn is_markdown_like(trimmed: &str) -> bool {
    if is_diff_like(trimmed) {
        return false;
    }
    trimmed.starts_with('#')
        || trimmed.contains("**")
        || trimmed.contains("*")
        || trimmed.contains("`")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_detection() {
        assert_eq!(detect_format(r#"{"key": "value"}"#), Some("json"));
        assert_eq!(detect_format(r#"[1, 2, 3]"#), Some("json"));
        assert_eq!(detect_format("key: value"), Some("yaml"));
        assert_eq!(detect_format("---\nkey: value"), Some("yaml"));
        assert_eq!(
            detect_format("<?xml version=\"1.0\"?><root></root>"),
            Some("xml")
        );
        assert_eq!(
            detect_format("<root><item>value</item></root>"),
            Some("xml")
        );
        assert_eq!(detect_format("name,age\nJohn,30"), Some("csv"));
        assert_eq!(detect_format("# Header\n**bold**"), Some("markdown"));
    }

    #[test]
    fn test_format_detection_edge_cases() {
        assert_eq!(detect_format(""), None);
        assert_eq!(detect_format("   \n\t  "), None);
        assert_eq!(
            detect_format(r#"  {"key": "value"}  "#),
            Some("json")
        );
        assert_eq!(
            detect_format(r#"{"key": "value", "nested": {"inner": "value"}}"#),
            Some("json")
        );
        assert_eq!(
            detect_format("key: value\nnested:\n  inner: value"),
            Some("yaml")
        );
    }

    #[test]
    fn test_diff_detection() {
        assert_eq!(
            detect_format("@@ -1,3 +1,4 @@\n-line 1\n+line 2"),
            Some("diff")
        );
        assert_eq!(
            detect_format("--- a/file\n+++ b/file\n@@ -1 +1 @@"),
            Some("diff")
        );
    }

    #[test]
    fn test_is_json_like() {
        assert!(is_json_like(r#"{"key": "value"}"#));
        assert!(is_json_like(r#"[1, 2, 3]"#));
        assert!(!is_json_like("# Header\nContent"));
    }

    #[test]
    fn test_is_yaml_like() {
        assert!(is_yaml_like("key: value"));
        assert!(is_yaml_like("---\nkey: value"));
        assert!(!is_yaml_like(r#"{"key": "value"}"#));
    }

    #[test]
    fn test_is_xml_like() {
        assert!(is_xml_like("<?xml version=\"1.0\"?><root></root>"));
        assert!(is_xml_like("<root><item>value</item></root>"));
        assert!(!is_xml_like(r#"{"key": "value"}"#));
    }

    #[test]
    fn test_is_toml_like() {
        assert!(is_toml_like("[user]\nname = \"John\""));
        assert!(is_toml_like("name = 'John'"));
        assert!(is_toml_like("key = {a=1, b=2}"));
        assert!(!is_toml_like("name = John")); // plain key=value = properties
        assert!(!is_toml_like(r#"{"key": "value"}"#));
    }

    #[test]
    fn test_is_csv_like() {
        assert!(is_csv_like("name,age\nJohn,30"));
        assert!(is_csv_like("John,30,Engineer\nJane,25,Designer"));
        assert!(!is_csv_like(r#"{"key": "value"}"#));
    }

    #[test]
    fn test_is_ini_like() {
        assert!(is_ini_like("[user]\nname = John"));
        assert!(is_ini_like("name = John\n[section]\nage = 30"));
        assert!(!is_ini_like("name = John\nage = 30")); // no sections = properties
        assert!(!is_ini_like(r#"{"key": "value"}"#));
    }

    #[test]
    fn test_is_env_like() {
        assert!(is_env_like("DATABASE_URL=host\nAPI_KEY=secret"));
        assert!(is_env_like("PATH=/usr/bin\nHOME=/home/user"));
        assert!(!is_env_like("key=value\nother=val")); // mixed case = properties
        assert!(!is_env_like("[section]\nkey=value")); // sections = ini
        assert!(!is_env_like("name,age\nJohn,30")); // csv
    }

    #[test]
    fn test_is_properties_like() {
        assert!(is_properties_like("app.name=value\napp.version=1.0"));
        assert!(is_properties_like("key=value\nother=val"));
        assert!(is_properties_like("!comment\nkey=value"));
        assert!(!is_properties_like("[section]\nkey=value")); // sections = ini
        assert!(!is_properties_like("name,age\nJohn,30")); // csv
    }

    #[test]
    fn test_is_markdown_like() {
        assert!(is_markdown_like("# Header"));
        assert!(is_markdown_like("**bold**"));
        assert!(is_markdown_like("```code```"));
        assert!(!is_markdown_like(r#"{"key": "value"}"#));
    }

    #[test]
    fn test_properties_env_detection() {
        assert_eq!(detect_format("DATABASE_URL=host\nAPI_KEY=secret"), Some("env"));
        assert_eq!(detect_format("app.name=value\napp.version=1.0"), Some("properties"));
        assert_eq!(detect_format("key=value\nother=val"), Some("properties"));
        // INI with sections still works
        assert_eq!(detect_format("[section]\nkey=value"), Some("ini"));
        assert_eq!(detect_format("[default]\nkey=value"), Some("ini"));
    }

    #[test]
    fn test_single_line_csv_not_detected() {
        // CSV requires multiple lines
        assert_eq!(detect_format("a,b,c"), None);
        assert_eq!(detect_format("a,b\nc,d"), Some("csv"));
    }

    #[test]
    fn test_yaml_separator_vs_diff() {
        // Bare "---" is YAML, "--- a/file" is diff
        assert_eq!(detect_format("---\nkey: value"), Some("yaml"));
        assert_eq!(detect_format("--- a/file\n+++ b/file"), Some("diff"));
    }

    #[test]
    fn test_ambiguous_inputs() {
        // Plain text with no structure
        assert_eq!(detect_format("just plain text"), None);
        // Single word
        assert_eq!(detect_format("hello"), None);
        // Just whitespace
        assert_eq!(detect_format("   \t\n  "), None);
    }

    #[test]
    fn test_json_edge_cases() {
        // JSON fragment without closing bracket
        assert_eq!(detect_format(r#"{"key": "value""#), Some("json"));
        // Array fragment
        assert_eq!(detect_format("[1, 2, 3"), Some("json"));
    }

    #[test]
    fn test_toml_edge_cases() {
        // TOML key-value
        assert_eq!(detect_format("key = 'value'"), Some("toml"));
        // Not TOML: starts with {
        assert_eq!(detect_format(r#"{"key": "value"}"#), Some("json"));
        // Not TOML: starts with <
        assert_eq!(detect_format("<html></html>"), Some("xml"));
    }

    #[test]
    fn test_ini_edge_cases() {
        // [section] is ambiguous: no quotes/arrays, so detected as INI
        assert_eq!(detect_format("[section]"), Some("ini"));
        // Has comma: rejected by all key-value detectors, returns None
        assert_eq!(detect_format("key=value,other"), None);
        // Not INI: starts with {
        assert_eq!(detect_format(r#"{"key": "value"}"#), Some("json"));
    }

    #[test]
    fn test_xml_self_closing() {
        assert_eq!(detect_format("<root><item/></root>"), Some("xml"));
        assert_eq!(detect_format("<br/>"), Some("xml"));
    }

    #[test]
    fn test_diff_yaml_list_distinguish() {
        // YAML list items without colons: not enough structure to identify format
        assert_eq!(detect_format("- item1\n- item2\n- item3"), None);
        // Diff with removed lines
        assert_eq!(
            detect_format("--- a/file\n+++ b/file\n-removed\n+added"),
            Some("diff")
        );
    }

    #[test]
    fn test_markdown_vs_yaml_list() {
        // Single asterisk line: could be markdown emphasis or YAML-like
        assert_eq!(detect_format("* item"), Some("markdown"));
        // Multiple asterisks: markdown
        assert_eq!(detect_format("**bold** and *italic*"), Some("markdown"));
    }

    #[test]
    fn test_detect_with_confidence_json() {
        let r = detect_format_with_confidence(r#"{"key": "value"}"#).unwrap();
        assert_eq!(r.format, "json");
        assert!(r.confidence >= 0.9);
    }

    #[test]
    fn test_detect_with_confidence_fragment() {
        let r = detect_format_with_confidence(r#"{"key": "value""#).unwrap();
        assert_eq!(r.format, "json");
        assert!(r.confidence < 0.9);
    }

    #[test]
    fn test_detect_with_confidence_none() {
        assert!(detect_format_with_confidence("hello").is_none());
        assert!(detect_format_with_confidence("").is_none());
    }

    #[test]
    fn test_detect_with_confidence_matches_detect_format() {
        for sample in [
            r#"{"a":1}"#,
            "name: John",
            "name,age\nJohn,30",
            "# Header",
            "DATABASE_URL=host\nAPI_KEY=secret",
        ] {
            let plain = detect_format(sample);
            let scored = detect_format_with_confidence(sample).map(|r| r.format);
            assert_eq!(plain, scored);
        }
    }

    // --- cargo-mutants guards (format_detection.rs) ---

    #[test]
    fn mutation_guard_json_confidence_bracketed_vs_fragment() {
        let full = detect_format_with_confidence(r#"{"a":1}"#).unwrap();
        assert_eq!(full.confidence, 0.95);
        let frag = detect_format_with_confidence(r#"{"a":1"#).unwrap();
        assert_eq!(frag.confidence, 0.75);
    }

    #[test]
    fn mutation_guard_xml_confidence_declaration_vs_bare_tag() {
        let decl = detect_format_with_confidence(r#"<?xml version="1.0"?><r/>"#).unwrap();
        assert_eq!(decl.format, "xml");
        assert_eq!(decl.confidence, 0.9);
        let bare = detect_format_with_confidence("<item>open").unwrap();
        assert_eq!(bare.format, "xml");
        assert_eq!(bare.confidence, 0.7);
    }

    #[test]
    fn mutation_guard_toml_confidence_table_and_equals() {
        let table = detect_format_with_confidence("name = \"x\"\n[app]\nversion = 1").unwrap();
        assert_eq!(table.format, "toml");
        assert_eq!(table.confidence, 0.85);
        let weak = detect_format_with_confidence("key = 'value'").unwrap();
        assert_eq!(weak.format, "toml");
        assert_eq!(weak.confidence, 0.7);
    }

    #[test]
    fn mutation_guard_markdown_confidence_hash_vs_weak_signal() {
        let strong = detect_format_with_confidence("# Title\n\nbody").unwrap();
        assert_eq!(strong.format, "markdown");
        assert_eq!(strong.confidence, 0.8);
        let weak = detect_format_with_confidence("* lone emphasis").unwrap();
        assert_eq!(weak.format, "markdown");
        assert_eq!(weak.confidence, 0.6);
    }

    #[test]
    fn mutation_guard_is_json_like_array_signals() {
        assert!(is_json_like("[1, 2]"));
        assert!(is_json_like(r#"["a"]"#));
        assert!(!is_json_like("[no comma or quote]"));
    }

    #[test]
    fn mutation_guard_is_yaml_like_rejects_json_and_braced_lines() {
        assert!(!is_yaml_like(r#"{"k":1}"#));
        assert!(!is_yaml_like("[1,2]"));
        assert!(!is_yaml_like("{key: value}"));
        assert!(is_yaml_like("title: Hello"));
    }

    #[test]
    fn mutation_guard_json_confidence_array_fragment() {
        // '[' without closing ']' must score as fragment (0.75), not bracketed (0.95)
        let frag = detect_format_with_confidence("[1, 2").unwrap();
        assert_eq!(frag.format, "json");
        assert_eq!(frag.confidence, 0.75);
    }

    #[test]
    fn mutation_guard_is_xml_like_requires_gt_and_close_tag() {
        // '<' without '>' is not XML
        assert!(!is_xml_like("<unclosed"));
        // '</' without '>' is not a close tag
        assert!(!is_xml_like("a </ b"));
        // '<' and '>' without '</' mid-string is not XML
        assert!(!is_xml_like("a < b > c"));
        // Mid-string real tag pair still counts
        assert!(is_xml_like("text <b>bold</b> tail"));
    }

    #[test]
    fn mutation_guard_is_toml_like_rejects_angle_and_hash_starts() {
        assert!(!is_toml_like("<x = \"v\""));
        assert!(!is_toml_like("#x = \"v\""));
        assert!(!is_toml_like("{a = \"v\""));
        // [[array-of-tables]] alone is a TOML signal even though it starts with '['
        assert!(is_toml_like("[[bin]]"));
    }

    #[test]
    fn mutation_guard_is_csv_like_rejects_structural_starts() {
        assert!(!is_csv_like("{\"a\":1,\n\"b\":2}"));
        assert!(!is_csv_like("[1,2\n3,4]"));
        assert!(!is_csv_like("<a,b\nc,d>"));
        assert!(!is_csv_like("# a,b\n# c,d"));
    }

    #[test]
    fn mutation_guard_is_ini_like_section_rules() {
        // Starts with '[' but no ']' anywhere
        assert!(!is_ini_like("[unclosed\nkey=value"));
        // Section line containing ',' is rejected even mid-file
        assert!(!is_ini_like("key=value\n[a,b]\nx=y"));
        // A ']' without a leading '[' on the same line is not a section
        assert!(!is_ini_like("k=v\nabc]def\nx=y"));
    }

    #[test]
    fn mutation_guard_is_env_like_rejects_prefixed_and_punctuated() {
        // '{' / '<' / ':' / ',' disqualify even with uppercase keys present
        assert!(!is_env_like("{\nA=b"));
        assert!(!is_env_like("<x\nA=b"));
        assert!(!is_env_like("A=b:c"));
        assert!(!is_env_like("A=b,c"));
        // '#' comment lines containing '=' must not dilute the uppercase ratio
        assert!(is_env_like("A=b\nk=v\n# note=x"));
    }

    #[test]
    fn mutation_guard_is_properties_like_comment_and_punctuated() {
        // '<' start disqualifies
        assert!(!is_properties_like("<tag\nk=v"));
        assert!(!is_properties_like("<x\nk=v"));
        // ':' disqualifies even with '=' present
        assert!(!is_properties_like("k=v:x"));
        // A '#' comment containing '=' is not a property line
        assert!(!is_properties_like("# a=b"));
    }

    #[test]
    fn mutation_guard_is_diff_like_hunk_and_header_rules() {
        // '@@' hunk needs TWO markers
        assert!(!is_diff_like("@@onlyone"));
        // Lone '@@ ... @@' hunk header is sufficient
        assert!(is_diff_like("@@ -1 +1 @@\nplain\ntext"));
        // '--- ' without '+++ ' is not a diff header pair
        assert!(!is_diff_like("--- a/file\nplain\ntext"));
        // Exactly two diff-prefix lines out of four is not a majority
        assert!(!is_diff_like("+a\n+b\np1\np2"));
        // Three or more diff-prefix lines out of three is
        assert!(is_diff_like("+a\n+b\nplain"));
        // Two lines total never reach the ratio check
        assert!(!is_diff_like("+a\n+b"));
        // A single '+' line is not a diff
        assert!(!is_diff_like("+a"));
    }

    #[test]
    fn mutation_guard_is_diff_like_yaml_exclusions() {
        // '- ' followed by non-alphanumeric is a diff line, not a YAML item
        assert!(is_diff_like("- !x\n+a\np"));
        // ' ' context markers are trimmed away before prefix checks, so
        // context-only input is not a diff; '+/-' lines still count
        assert!(!is_diff_like(" ctx\n ctx2\nplain"));
        assert!(is_diff_like(" ctx\n+a\n-b"));
        // Bare '---'/'+++' separator lines are excluded from the count
        assert!(!is_diff_like("---\n+++\nplain"));
        // '+++' alone is not a diff line
        assert!(!is_diff_like("+++\n+++\nplain"));
        // Ratio boundary: exactly 0.5 is not a diff
        assert!(!is_diff_like("+a\n+b\np1\np2"));
        // One diff line in four is below threshold
        assert!(!is_diff_like("+a\np1\np2\np3"));
    }

    // --- formalmethods bounded proof ---
    // Exhaustive check over a 18-symbol alphabet^3: detection never panics,
    // always returns a known format with confidence in [0, 1], and
    // `detect_format` agrees with `detect_format_with_confidence`.

    #[test]
    fn proof_detect_format_sanity() {
        use formalmethods::{ProofVerdict, proof};

        const ALPHA: &[char] = &[
            'a', ':', ',', '=', '"', '\'', '{', '}', '[', ']', '<', '>', '-', '+', '@', '#', ' ', '\n',
        ];
        const KNOWN: &[&str] = &[
            "json", "diff", "yaml", "xml", "toml", "csv", "env", "properties", "ini", "markdown",
        ];

        let r = proof::verify(|| {
            let s: String = (0..3).map(|_| proof::any_of(ALPHA)).collect();
            if let Some(res) = detect_format_with_confidence(&s) {
                proof::assert(KNOWN.contains(&res.format), "format is known");
                proof::assert(
                    (0.0..=1.0).contains(&res.confidence),
                    "confidence in [0, 1]",
                );
                proof::assert(
                    detect_format(&s) == Some(res.format),
                    "detect_format agrees",
                );
            }
        });
        assert_eq!(r.verdict, ProofVerdict::Verified);
    }
}
