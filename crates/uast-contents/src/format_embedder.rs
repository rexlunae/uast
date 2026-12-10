//! The placeholders of format strings, as parts embedded in prose.

use std::ops::Range;

use serde::{Deserialize, Serialize};
use uast_core::{SourceLanguage, Tree, TreeBuilder};
use uast_natural_language::Embedder;

use crate::format_role::FormatRole;
use crate::parts::Parts;
use crate::tiling;

/// Finds the placeholders of a format string (`%d`, `%-5.2f`, `%(name)s`,
/// `{}`, `{0:>8}`, `{name!r}`) inside the prose around them, and reads each
/// one into its parts: `code:printf` for the `%` family of C, Python, Go and
/// Java, and `code:brace-format` for the `{}` family of Python, Rust, C++ and
/// C#. Doubled `%%`, `{{` and `}}` are placeholders too, since they are the
/// format language's escapes, not the prose's characters.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatEmbedder {
    /// Whether `%` placeholders are read.
    pub printf: bool,
    /// Whether `{}` placeholders are read.
    pub brace: bool,
}

impl FormatEmbedder {
    /// The placeholder families a program in `host` uses.
    pub fn for_host(host: &SourceLanguage) -> Self {
        let name = host.to_string();
        let name = name.split('@').next().unwrap_or_default();
        Self {
            printf: !matches!(name, "code:rust" | "code:c#"),
            brace: matches!(
                name,
                "code:python" | "code:rust" | "code:c++" | "code:c#" | "code:kotlin"
            ),
        }
    }

    /// Whether `text` holds a placeholder other than an escape.
    pub fn has_placeholders(&self, text: &str) -> bool {
        self.placeholders(text)
            .iter()
            .any(|range| !matches!(&text[range.clone()], "%%" | "{{" | "}}"))
    }

    /// The placeholders of `text`, in order.
    fn placeholders(&self, text: &str) -> Vec<Range<usize>> {
        let bytes = text.as_bytes();
        let mut found = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            let end = match bytes[at] {
                b'%' if self.printf => printf_parts(text, at).map(|parts| parts.end),
                b'{' | b'}' if self.brace => brace_parts(text, at).map(|parts| parts.end),
                _ => None,
            };
            match end {
                Some(end) => {
                    found.push(at..end);
                    at = end;
                }
                None => at += 1,
            }
        }
        found
    }
}

impl Embedder for FormatEmbedder {
    fn find(&self, source: &str) -> Vec<Range<usize>> {
        self.placeholders(source)
    }

    fn read(&self, text: &str) -> Option<Tree> {
        let (parts, language) = match text.as_bytes().first()? {
            b'%' => (printf_parts(text, 0)?, "printf"),
            _ => (brace_parts(text, 0)?, "brace-format"),
        };
        if parts.end != text.len() {
            return None;
        }
        let mut builder = TreeBuilder::new();
        let mut children = Vec::new();
        for (start, end, role) in parts.pieces {
            let id = tiling::role_token(&mut builder, text, start, end, role)?;
            children.push((start, end, id));
        }
        let body = tiling::group(
            &mut builder,
            text,
            0,
            text.len(),
            FormatRole::Placeholder,
            &children,
        )?;
        tiling::finish(builder, body, text, &tiling::grammar(language))
    }
}

/// The length of the run at `at` of bytes satisfying `accept`.
fn run(bytes: &[u8], at: usize, accept: impl Fn(u8) -> bool) -> usize {
    bytes[at.min(bytes.len())..]
        .iter()
        .take_while(|&&b| accept(b))
        .count()
}

/// The `printf` placeholder starting at the `%` at `at`:
/// `%[(key)][flags][width][.precision][length]conversion`.
fn printf_parts(text: &str, at: usize) -> Option<Parts> {
    let bytes = text.as_bytes();
    let mut parts = Parts::new();
    parts.piece(at, at + 1, FormatRole::Introducer);
    let mut i = at + 1;
    if bytes.get(i) == Some(&b'%') {
        parts.piece(i, i + 1, FormatRole::Escape);
        return Some(parts);
    }
    if bytes.get(i) == Some(&b'(') {
        let close = text[i..].find(')')? + i;
        if !text[i + 1..close]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return None;
        }
        parts.piece(i, close + 1, FormatRole::Key);
        i = close + 1;
    }
    let flags = run(bytes, i, |b| matches!(b, b'-' | b'+' | b'#' | b'0' | b'\''));
    parts.piece(i, i + flags, FormatRole::Flags);
    i += flags;
    let width = if bytes.get(i) == Some(&b'*') {
        1
    } else {
        run(bytes, i, |b| b.is_ascii_digit())
    };
    parts.piece(i, i + width, FormatRole::Width);
    i += width;
    if bytes.get(i) == Some(&b'.') {
        let digits = if bytes.get(i + 1) == Some(&b'*') {
            1
        } else {
            run(bytes, i + 1, |b| b.is_ascii_digit())
        };
        parts.piece(i, i + 1 + digits, FormatRole::Precision);
        i += 1 + digits;
    }
    let length = ["hh", "ll", "h", "l", "L", "q", "j", "z", "t"]
        .iter()
        .find(|length| text[i..].starts_with(*length))
        .map_or(0, |length| length.len());
    parts.piece(i, i + length, FormatRole::Length);
    i += length;
    match bytes.get(i) {
        Some(
            b'd' | b'i' | b'o' | b'u' | b'x' | b'X' | b'e' | b'E' | b'f' | b'F' | b'g' | b'G'
            | b'a' | b'A' | b'c' | b's' | b'p' | b'r' | b'v' | b'q' | b'T' | b't' | b'b',
        ) => {
            // Go's `%v` and `%q`, Python's `%r`, after a key or flags only
            // when they are plainly conversions.
            parts.piece(i, i + 1, FormatRole::Conversion);
            Some(parts)
        }
        _ => None,
    }
}

/// The `{}` placeholder starting at `at`: `{{`, `}}`, or
/// `{[field][!conversion][:spec]}`.
fn brace_parts(text: &str, at: usize) -> Option<Parts> {
    let bytes = text.as_bytes();
    let mut parts = Parts::new();
    match (bytes.get(at), bytes.get(at + 1)) {
        (Some(b'{'), Some(b'{')) | (Some(b'}'), Some(b'}')) => {
            parts.piece(at, at + 2, FormatRole::Escape);
            return Some(parts);
        }
        (Some(b'{'), _) => {}
        _ => return None,
    }
    let close = text[at + 1..].find(['}', '{'])? + at + 1;
    if bytes[close] != b'}' {
        return None;
    }
    let inner = &text[at + 1..close];
    let (head, spec) = match inner.find(':') {
        Some(colon) => (&inner[..colon], Some(colon)),
        None => (inner, None),
    };
    let (field, conversion) = match head.find('!') {
        Some(bang) => (&head[..bang], Some(&head[bang..])),
        None => (head, None),
    };
    if !field
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'[' | b']'))
        || conversion.is_some_and(|c| !matches!(c, "!r" | "!s" | "!a"))
    {
        return None;
    }
    parts.piece(at, at + 1, FormatRole::Open);
    let mut i = at + 1;
    parts.piece(i, i + field.len(), FormatRole::Field);
    i += field.len();
    if let Some(conversion) = conversion {
        parts.piece(i, i + conversion.len(), FormatRole::Conversion);
        i += conversion.len();
    }
    if let Some(colon) = spec {
        parts.piece(i, at + 1 + inner.len(), FormatRole::Spec);
        debug_assert_eq!(at + 1 + colon, i);
        i = close;
    }
    parts.piece(i, close + 1, FormatRole::Close);
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::FormatEmbedder;
    use uast_natural_language::Embedder;

    fn both() -> FormatEmbedder {
        FormatEmbedder {
            printf: true,
            brace: true,
        }
    }

    #[test]
    fn placeholders_are_found_in_prose() {
        let text = "Copied %d of %-5.2f%% files to %(dest)s; {} left, {name!r:>8}, {{ok}}";
        let found: Vec<&str> = both().find(text).into_iter().map(|r| &text[r]).collect();
        assert_eq!(
            found,
            [
                "%d",
                "%-5.2f",
                "%%",
                "%(dest)s",
                "{}",
                "{name!r:>8}",
                "{{",
                "}}"
            ]
        );
    }

    #[test]
    fn a_percent_in_prose_is_not_a_placeholder() {
        assert!(!both().has_placeholders("50% off, 100 % sure"));
        assert!(!both().has_placeholders("set {a, b}"));
    }

    #[test]
    fn a_placeholder_reads_into_its_parts() {
        let tree = both().read("%-5.2f").expect("reads");
        let leaves: Vec<_> = tree
            .pre_order_ids()
            .into_iter()
            .filter(|&id| tree.node(id).is_leaf())
            .map(|id| tree.node(id).span)
            .collect();
        assert_eq!(leaves.len(), 5, "% - 5 .2 f");
        assert_eq!(
            tree.node(tree.root())
                .attribute(uast_core::AttributeKey::Language)
                .unwrap()
                .as_text(),
            Some("code:printf")
        );
    }

    #[test]
    fn parts_carry_their_format_role() {
        let roles = |text: &str| -> Vec<String> {
            let tree = both().read(text).expect("reads");
            tree.pre_order_ids()
                .into_iter()
                .filter_map(|id| tree.node(id).attribute("role")?.as_text())
                .map(str::to_string)
                .collect()
        };
        assert_eq!(
            roles("%(n)-5.2lf"),
            [
                "placeholder",
                "introducer",
                "key",
                "flags",
                "width",
                "precision",
                "length",
                "conversion"
            ]
        );
        assert_eq!(
            roles("{name!r:>8}"),
            [
                "placeholder",
                "open",
                "field",
                "conversion",
                "spec",
                "close"
            ]
        );
        assert_eq!(roles("{{"), ["placeholder", "escape"]);
    }
}
