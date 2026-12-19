//! XML repair module

use std::borrow::Cow;

use crate::error::Result;
use crate::traits::{Repair, RepairStrategy, Validator};


#[inline]
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Byte-level name-char check for the tag scanner: ASCII word chars plus
/// non-ASCII lead/continuation bytes (valid inside XML names).
#[inline]
fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// One structural XML tag occurrence with byte positions.
struct TagSpan {
    /// Byte index of `<`.
    start: usize,
    /// Byte range of the tag name (after `<` or `</`).
    name_start: usize,
    name_end: usize,
    /// Byte index just past the closing `>`.
    end: usize,
    is_close: bool,
}

/// Scan structural tags (`<name ...>` / `</name>`), skipping declarations,
/// comments, and CDATA (anything whose first inner char is `?` or `!`).
fn scan_tag_spans(content: &str) -> Vec<TagSpan> {
    let bytes = content.as_bytes();
    let n = bytes.len();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < n {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if i + 1 < n && (bytes[i + 1] == b'?' || bytes[i + 1] == b'!') {
            // `<?xml ...?>` / `<!-- ... -->` / `<![CDATA[ ...]]>`: skip to the
            // next `>` — the same contract the validator uses for `?`/`!`.
            let mut j = i + 1;
            while j < n && bytes[j] != b'>' {
                j += 1;
            }
            i = if j < n { j + 1 } else { n };
            continue;
        }
        let is_close = i + 1 < n && bytes[i + 1] == b'/';
        let name_start = if is_close { i + 2 } else { i + 1 };
        if name_start >= n {
            break;
        }
        let mut j = name_start;
        while j < n && is_word_byte(bytes[j]) {
            j += 1;
        }
        if j == name_start {
            // `<` not starting a tag (comparison operator, stray bracket).
            i += 1;
            continue;
        }
        let (end, valid) = if is_close {
            // Closing tag: optional whitespace, then `>`.
            let mut k = j;
            while k < n && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            if k < n && bytes[k] == b'>' { (k + 1, true) } else { (n, false) }
        } else {
            // Opening tag: attributes run to the next `>`.
            let mut k = j;
            while k < n && bytes[k] != b'>' {
                k += 1;
            }
            if k < n { (k + 1, true) } else { (n, false) }
        };
        if !valid {
            i += 1;
            continue;
        }
        spans.push(TagSpan { start: i, name_start, name_end: j, end, is_close });
        i = end;
    }
    spans
}

/// Balance the tag stack, in priority order:
///
/// 1. A closer matching the innermost open tag pops it.
/// 2. A closer matching a deeper tag means tags above it were never closed
///    — their closers are inserted before it.
/// 3. A closer matching nothing is a typo (`</childn>`): rewritten to the
///    innermost open tag. With nothing open, it is an orphan and dropped.
/// 4. At end-of-input, anything still open (truncated document) gets its
///    closer appended, innermost first.
///
/// Unlike the previous append-only version, closers land in the right place,
/// so the repaired document passes the stack validator.
fn fix_unclosed_tags(content: &str) -> String {
    let spans = scan_tag_spans(content);
    let mut stack: Vec<&str> = Vec::new();
    let mut out = String::with_capacity(content.len());
    let mut last = 0usize;

    for tag in &spans {
        let name = &content[tag.name_start..tag.name_end];
        if !tag.is_close {
            // `<name .../>` closes itself; only `<name ...>` pushes.
            let self_closing = content[tag.name_end..tag.end].trim_end().ends_with('/');
            if !self_closing {
                stack.push(name);
            }
            continue;
        }
        match stack.iter().rposition(|&open| open == name) {
            Some(idx) if idx + 1 == stack.len() => {
                stack.pop();
            }
            Some(idx) => {
                out.push_str(&content[last..tag.start]);
                while stack.len() > idx + 1 {
                    out.push_str("</");
                    out.push_str(stack.pop().unwrap());
                    out.push('>');
                }
                stack.pop();
                last = tag.start;
            }
            None => {
                out.push_str(&content[last..tag.start]);
                if let Some(&expected) = stack.last() {
                    out.push_str("</");
                    out.push_str(expected);
                    out.push('>');
                    stack.pop();
                }
                last = tag.end;
            }
        }
    }
    out.push_str(&content[last..]);
    while let Some(open) = stack.pop() {
        out.push_str("</");
        out.push_str(open);
        out.push('>');
    }
    out
}

/// Quote unquoted XML attribute values.
///
/// Mirrors the regex `(\w+)=([^"'\s>]+)` → `name="value"`. A word run
/// followed by `=` and a run of chars that are not quotes, whitespace, or
/// `>` gets wrapped in double quotes.
fn quote_attributes(content: &str) -> String {
    let chars: Vec<char> = content.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    while i < n {
        if is_word_char(chars[i]) && (i == 0 || !is_word_char(chars[i - 1]))
            && let Some((name, value, end)) = match_attr(&chars, i) {
                out.push_str(&name);
                out.push_str("=\"");
                out.push_str(&value);
                out.push('"');
                i = end;
                continue;
            }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Match `(\w+)=([^"'\s>]+)` starting at a word-run start `i`.
fn match_attr(chars: &[char], i: usize) -> Option<(String, String, usize)> {
    let n = chars.len();
    let mut j = i;
    while j < n && is_word_char(chars[j]) {
        j += 1;
    }
    let name: String = chars[i..j].iter().collect();
    if j >= n || chars[j] != '=' {
        return None;
    }
    let vstart = j + 1;
    if vstart >= n {
        return None;
    }
    // [^"'\s>]+
    let vchar = |c: char| c != '"' && c != '\'' && !c.is_whitespace() && c != '>';
    if !vchar(chars[vstart]) {
        return None;
    }
    let mut k = vstart;
    while k < n && vchar(chars[k]) {
        k += 1;
    }
    let value: String = chars[vstart..k].iter().collect();
    Some((name, value, k))
}

/// XML repairer that can fix common XML issues
///
/// Uses trait-based composition with GenericRepairer for better modularity
pub struct XmlRepairer {
    pub inner: crate::repairer_base::GenericRepairer,
}

impl XmlRepairer {
    /// Create a new XML repairer
    pub fn new() -> Self {
        let strategies: Vec<Box<dyn RepairStrategy>> = vec![
            Box::new(FixUnclosedTagsStrategy),
            Box::new(FixMalformedAttributesStrategy),
            Box::new(FixInvalidCharactersStrategy),
            Box::new(FixMissingQuotesStrategy),
            Box::new(FixSelfClosingTagsStrategy),
            Box::new(AddXmlDeclarationStrategy),
        ];

        let validator: Box<dyn Validator> = Box::new(XmlValidator);
        let inner = crate::repairer_base::GenericRepairer::new(validator, strategies);

        Self { inner }
    }
}

impl Default for XmlRepairer {
    fn default() -> Self {
        Self::new()
    }
}

impl Repair for XmlRepairer {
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

        // Calculate confidence based on XML-like patterns
        let mut score: f64 = 0.0;

        // Check for XML declaration
        if content.trim().starts_with("<?xml") {
            score += 0.3;
        }

        // Check for opening tags
        if content.contains('<') && content.contains('>') {
            score += 0.3;
        }

        // Check for proper tag structure
        let open_tags = content.matches('<').count();
        let close_tags = content.matches('>').count();
        if open_tags == close_tags {
            score += 0.2;
        }

        // Check for attributes
        if content.contains('=') {
            score += 0.1;
        }

        // Check for content between tags
        if content.contains("</") {
            score += 0.1;
        }

        score.min(1.0)
    }
}

/// XML validator
pub struct XmlValidator;

impl Validator for XmlValidator {
    fn is_valid(&self, content: &str) -> bool {
        xml_structure_valid(content)
    }

    fn validate(&self, content: &str) -> Vec<String> {
        if content.trim().is_empty() {
            return vec!["Empty XML content".to_string()];
        }
        if xml_structure_valid(content) {
            vec![]
        } else {
            vec!["XML structure validation failed".to_string()]
        }
    }
}

fn xml_structure_valid(content: &str) -> bool {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return false;
    }

    let mut stack: Vec<String> = Vec::new();
    let mut rest = trimmed;
    while let Some(start) = rest.find('<') {
        let Some(rel_end) = rest[start..].find('>') else {
            return false;
        };
        let tag_inner = rest[start + 1..start + rel_end].trim();
        rest = &rest[start + rel_end + 1..];

        if tag_inner.is_empty() || tag_inner.starts_with('?') || tag_inner.starts_with('!') {
            continue;
        }

        // Reject unquoted attribute values inside tags (e.g., <tag attr=value>)
        if tag_inner.contains('=')
            && !tag_inner.contains('"')
            && !tag_inner.contains('\'')
        {
            return false;
        }

        let self_closing = tag_inner.ends_with('/');
        let inner = tag_inner.trim_end_matches('/').trim();
        if let Some(stripped) = inner.strip_prefix('/') {
            let name = stripped.split_whitespace().next().unwrap_or("");
            match stack.pop() {
                Some(open) if open == name => {}
                _ => return false,
            }
        } else {
            let name = inner.split_whitespace().next().unwrap_or("").to_string();
            if name.is_empty() {
                return false;
            }
            if !self_closing {
                stack.push(name);
            }
        }
    }

    stack.is_empty()
}

/// Strategy to fix unclosed tags
struct FixUnclosedTagsStrategy;

impl RepairStrategy for FixUnclosedTagsStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(fix_unclosed_tags(content)))
    }

    fn priority(&self) -> u8 {
        6
    }

    fn name(&self) -> &str {
        "FixUnclosedTagsStrategy"
    }
}

/// Strategy to fix malformed attributes
struct FixMalformedAttributesStrategy;

impl RepairStrategy for FixMalformedAttributesStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(quote_attributes(content)))
    }

    fn priority(&self) -> u8 {
        5
    }

    fn name(&self) -> &str {
        "FixMalformedAttributesStrategy"
    }
}

/// Strategy to fix invalid characters
struct FixInvalidCharactersStrategy;

impl RepairStrategy for FixInvalidCharactersStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let mut result = String::with_capacity(content.len() * 2);
        let mut chars = content.chars().peekable();

        while let Some(ch) = chars.next() {
            if ch == '&' {
                let mut entity = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_alphanumeric() || c == '#' {
                        entity.push(c);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if chars.peek() == Some(&';') && !entity.is_empty() {
                    // Existing entity reference — preserve it
                    result.push('&');
                    result.push_str(&entity);
                    result.push(';');
                    chars.next(); // consume ';'
                } else {
                    // Bare ampersand — escape it
                    result.push_str("&amp;");
                    result.push_str(&entity);
                }
            } else {
                result.push(ch);
            }
        }

        Ok(Cow::Owned(result))
    }

    fn priority(&self) -> u8 {
        4
    }

    fn name(&self) -> &str {
        "FixInvalidCharactersStrategy"
    }
}

/// Strategy to fix missing quotes around attribute values
struct FixMissingQuotesStrategy;

impl RepairStrategy for FixMissingQuotesStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        Ok(Cow::Owned(quote_attributes(content)))
    }

    fn priority(&self) -> u8 {
        3
    }

    fn name(&self) -> &str {
        "FixMissingQuotesStrategy"
    }
}

/// Strategy to fix self-closing tags
struct FixSelfClosingTagsStrategy;

impl RepairStrategy for FixSelfClosingTagsStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        // The original regex `<(\w+)([^>]*)/>` reconstructed each self-closing
        // tag verbatim from its captures, making this a no-op. Preserve that
        // behavior by returning the content unchanged.
        Ok(Cow::Borrowed(content))
    }

    fn priority(&self) -> u8 {
        2
    }

    fn name(&self) -> &str {
        "FixSelfClosingTagsStrategy"
    }
}

/// Strategy to add XML declaration
struct AddXmlDeclarationStrategy;

impl RepairStrategy for AddXmlDeclarationStrategy {
    fn apply<'a>(&'a self, content: &'a str) -> Result<Cow<'a, str>> {
        let trimmed = content.trim();

        if !trimmed.starts_with("<?xml") {
            Ok(Cow::Owned(format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{trimmed}"
            )))
        } else {
            Ok(Cow::Borrowed(trimmed))
        }
    }

    fn priority(&self) -> u8 {
        1
    }

    fn name(&self) -> &str {
        "AddXmlDeclarationStrategy"
    }
}
