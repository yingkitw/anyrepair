//! Repair-fidelity scorecard: every format the crate claims to support must
//! repair its canonical damage scenarios back to validator-valid output
//! (AGENTS.md fidelity contract: damage → repair → validate).

use anyrepair::{create_validator, repair_with_format};

/// One scorecard entry: repair `damaged` in `format`, then require the
/// validator to accept the result.
fn assert_repairs_to_valid(format: &str, damaged: &str) {
    let repaired = repair_with_format(damaged, format)
        .unwrap_or_else(|e| panic!("{format}: repair failed: {e}"));
    let validator = create_validator(format).expect("validator");
    assert!(
        validator.is_valid(&repaired),
        "{format}: repaired output still invalid:\n  input:   {damaged:?}\n  output:  {repaired:?}"
    );
    assert!(
        !repaired.trim().is_empty(),
        "{format}: repair produced empty output"
    );
}

#[test]
fn fidelity_json() {
    // Missing closing brace + trailing comma + Python bool + unquoted key.
    let damaged = r#"{ "name": "x", "count": True, "tags": ["a", "b",], "nested": {"k": 1}"#;
    assert_repairs_to_valid("json", damaged);
    let repaired = repair_with_format(damaged, "json").unwrap();
    assert!(repaired.contains(r#""count": true"#));
    assert!(repaired.contains(r#""tags": ["a", "b"]"#));
}

#[test]
fn fidelity_yaml() {
    // Missing colon, bad list indent, tab indent.
    let damaged = "name test\nlist\n  - a\n\t- b\nvalue:\n  - 1\n  -2\n";
    assert_repairs_to_valid("yaml", damaged);
}

#[test]
fn fidelity_markdown() {
    // Unclosed code fence + missing header space.
    let damaged = "#Header\n\nSome text with `code\n```rust\nfn main() {}\n- item1\n*item2\n";
    assert_repairs_to_valid("markdown", damaged);
    let repaired = repair_with_format(damaged, "markdown").unwrap();
    assert_eq!(repaired.matches("```").count(), 2, "fence must be closed");
    assert!(repaired.contains("# Header"));
}

#[test]
fn fidelity_xml() {
    // Unclosed tag + typo'd closer + unquoted attribute + no declaration.
    let damaged = "<root>\n  <item id=1 type=\"a\">text</item>\n  <nested>\n    <child>value</childn>\n  </nested>\n</root>\n";
    assert_repairs_to_valid("xml", damaged);
    let repaired = repair_with_format(damaged, "xml").unwrap();
    // The typo'd closer is rewritten in place, not re-appended at the end.
    assert!(repaired.contains("</child>"));
    assert!(repaired.contains(r#"id="1""#));
    assert!(
        repaired.ends_with("</root>"),
        "closers must land in order, not appended after </root>: {repaired:?}"
    );
}

#[test]
fn fidelity_toml() {
    // Truncated table header + trailing array comma + bare key with spaces.
    let damaged = "[server\nhost = \"localhost\"\nport = 8080\nlist = [1, 2, 3,]\nkey with space = \"v\"\n";
    assert_repairs_to_valid("toml", damaged);
    let repaired = repair_with_format(damaged, "toml").unwrap();
    assert!(repaired.contains("[server]"));
    // Numbers stay bare; arrays stay arrays (never stringified).
    assert!(repaired.contains("port = 8080"));
    assert!(repaired.contains("list = [1, 2, 3]"));
    // Multi-line documents are repaired per line (strategies were
    // whole-content-anchored no-ops before).
    assert!(repaired.contains("\"key with space\" = \"v\""));
}

#[test]
fn fidelity_csv() {
    // Unterminated quote + ragged row + plain-text header (must survive).
    let damaged = "name,age,city\nAlice,30,\"NYC\nBob,25,LA,extra\n";
    assert_repairs_to_valid("csv", damaged);
    let repaired = repair_with_format(damaged, "csv").unwrap();
    // The existing header is preserved (no synthetic column_1 row).
    assert!(repaired.starts_with("name,age,city"));
    // Ragged row aligned to the header's column count.
    assert!(repaired.contains("Bob,25,LA"));
}

#[test]
fn fidelity_ini() {
    // Missing `]` + missing `=` signs.
    let damaged = "[database\nhost localhost\nport = 5432\n[server\n  timeout 30\n";
    assert_repairs_to_valid("ini", damaged);
}

#[test]
fn fidelity_diff() {
    // Missing ` ` prefix on a context line.
    let damaged = "--- a/file.c\n+++ b/file.c\n@@ -10,4 +10,4 @@\n context line\n-old line\n+new line\n extra context\n";
    assert_repairs_to_valid("diff", damaged);
    let repaired = repair_with_format(damaged, "diff").unwrap();
    assert!(repaired.contains(" extra context"));
}

#[test]
fn fidelity_properties() {
    // Missing `=` + continuation line.
    let damaged = "db.host localhost\nmax connections = 10\npath\\\\\ncontinue here\ndb.port=5432\n";
    assert_repairs_to_valid("properties", damaged);
    let repaired = repair_with_format(damaged, "properties").unwrap();
    assert!(repaired.contains("db.host=localhost"));
}

#[test]
fn fidelity_env() {
    // Missing `=` + spaces around `=` + lowercase key.
    let damaged = "DATABASE_URL postgres://localhost/db\nMY_KEY = value\nlowercase_key=1\n# comment\n";
    assert_repairs_to_valid("env", damaged);
    let repaired = repair_with_format(damaged, "env").unwrap();
    assert!(repaired.contains("DATABASE_URL=postgres://localhost/db"));
    assert!(repaired.contains("MY_KEY=value"));
}

/// Every claimed text format repairs its canonical damage back to validity
/// in ONE pass (no strategy needed twice / no convergence loop).
#[test]
fn fidelity_all_text_formats_single_pass() {
    let cases: &[(&str, &str)] = &[
        ("json", r#"{"a": True, "b": [1, 2,],"#),
        ("yaml", "key value\n- 1\n -2\n"),
        ("markdown", "##Bad\n```js\ncode\n"),
        ("xml", "<a><b>x</a>"),
        ("toml", "[t\na = [1,]"),
        ("csv", "h1,h2\n\"a\nb,c\n"),
        ("ini", "[s\nk v\n"),
        ("diff", "@@\n-old\n extra\n"),
        ("properties", "a b\n"),
        ("env", "A b\n"),
    ];
    for &(format, damaged) in cases {
        assert_repairs_to_valid(format, damaged);
    }
}