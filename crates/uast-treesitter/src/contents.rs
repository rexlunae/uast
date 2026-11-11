//! Finding and decoding the literal text inside strings and comments, so a
//! [`ContentReader`] can read it and the walker can graft the result losslessly.

use tree_sitter::Node as Cst;
use uast_core::{AttributeValue, NodeId, NodeType, Span, TokenKind, Tree, TreeBuilder};

use crate::decoded::Decoded;
use crate::markers::Markers;
use crate::spine::Walk;
use crate::{Content, ContentReader, ContentRole, KindMapper};

/// The grammar kinds that hold a string's literal text, across the bundled
/// tree-sitter grammars (C, C++, Python, Rust, JavaScript, TypeScript, Go,
/// Java), and the escapes between them.
const CONTENT_KINDS: &[&str] = &[
    "string_content",
    "string_fragment",
    "multiline_string_fragment",
    "interpreted_string_literal_content",
    "raw_string_literal_content",
    "raw_string_content",
    "escape_sequence",
    // Rust gives a documentation comment's text its own node.
    "doc_comment",
];

/// Whether `node` is literal text, or an escape inside it.
pub(crate) fn is_content(node: Cst<'_>) -> bool {
    CONTENT_KINDS.contains(&node.kind())
}

/// Whether `node` is a comment read as a whole: every grammar's comment, except
/// one whose text the grammar already isolates (a Rust `doc_comment`), which is
/// read as a run of content instead.
pub(crate) fn is_plain_comment(node: Cst<'_>) -> bool {
    matches!(node.kind(), "comment" | "line_comment" | "block_comment") && {
        let mut cursor = node.walk();
        !node
            .children(&mut cursor)
            .any(|child| child.kind() == "doc_comment")
    }
}

/// Reads one run of string content, `start..end` in the source, under the CST
/// node `host`, and grafts the result. `None` when the reader declines.
pub(crate) fn read_run<M: KindMapper>(
    builder: &mut TreeBuilder,
    walk: &Walk<'_, M>,
    reader: &dyn ContentReader,
    host: Cst<'_>,
    start: usize,
    end: usize,
) -> Result<Option<NodeId>, String> {
    let mut escapes = Vec::new();
    collect_escapes(host, start, end, &mut escapes);
    let decoded = decode(walk.source, start, end, &escapes);
    let role = if host.kind().contains("comment") {
        ContentRole::DocComment
    } else if is_docstring(host) {
        ContentRole::Docstring
    } else {
        ContentRole::String
    };
    let callee = callee(host).map(|node| &walk.source[node.byte_range()]);
    let interpolated = {
        let mut cursor = host.walk();
        host.children(&mut cursor).any(|child| {
            matches!(
                child.kind(),
                "interpolation" | "template_substitution" | "string_interpolation"
            )
        })
    };
    let content = Content {
        role,
        text: &decoded.text,
        host: walk.dialect,
        callee,
        interpolated,
    };
    graft(builder, reader, &content, &decoded)
}

/// The markers and read text of a comment, or `None` when the reader declines.
pub(crate) fn read_comment<M: KindMapper>(
    builder: &mut TreeBuilder,
    walk: &Walk<'_, M>,
    reader: &dyn ContentReader,
    cst: Cst<'_>,
    span: Span,
) -> Result<Option<Vec<NodeId>>, String> {
    let (start, end) = (span.start as usize, span.end as usize);
    let text = &walk.source[start..end];
    let Some(markers) = comment_markers(text) else {
        return Ok(None);
    };
    let body_start = start + markers.open.len();
    let body_end = end - markers.close.len();
    let decoded = if markers.margins {
        strip_margins(walk.source, body_start, body_end)
    } else {
        Decoded {
            text: walk.source[body_start..body_end].to_string(),
            places: Vec::new(),
            start: body_start as u64,
            end: body_end as u64,
        }
    };
    let role = if markers.documentation {
        ContentRole::DocComment
    } else {
        ContentRole::Comment
    };
    let _ = cst;
    let content = Content {
        role,
        text: &decoded.text,
        host: walk.dialect,
        callee: None,
        interpolated: false,
    };
    let mark = builder.len();
    let Some(body) = graft(builder, reader, &content, &decoded)? else {
        return Ok(None);
    };
    let mut children = Vec::with_capacity(3);
    let open = marker(builder, start, body_start);
    let close = (body_end < end).then(|| marker(builder, body_end, end));
    match (open, close) {
        (Ok(open), None) => children.extend([open, body]),
        (Ok(open), Some(Ok(close))) => children.extend([open, body, close]),
        _ => {
            builder.truncate(mark);
            return Ok(None);
        }
    }
    Ok(Some(children))
}

/// The markers of `text`, a whole comment: the leading run of punctuation
/// (`//`, `///`, `#`, `/*`, `/**`, `--`, `<!--`), and for a block comment the
/// matching close. `None` for a comment with no text between them.
fn comment_markers(text: &str) -> Option<Markers<'_>> {
    const BLOCKS: &[(&str, &str)] = &[("/*", "*/"), ("<!--", "-->"), ("(*", "*)"), ("{-", "-}")];
    let lead = text
        .char_indices()
        .find(|(_, c)| !c.is_ascii_punctuation())
        .map_or(text.len(), |(i, _)| i);
    let block = BLOCKS
        .iter()
        .find(|(open, close)| text.starts_with(open) && text.len() >= open.len() + close.len());
    let (open, close) = match block {
        Some((open, close)) if text.ends_with(close) => {
            // `/**` and `/*!` open documentation; the margin of `*`s is the
            // comment's, not its text's.
            let open_len = lead.min(text.len() - close.len()).max(open.len());
            (&text[..open_len], &text[text.len() - close.len()..])
        }
        _ => (&text[..lead], ""),
    };
    if open.len() + close.len() >= text.len() {
        return None;
    }
    let documentation = matches!(open, "///" | "//!" | "/**" | "/*!");
    Some(Markers {
        open,
        close,
        margins: open.starts_with("/*"),
        documentation,
    })
}

/// The text of a block comment's body with the `*` margin of each
/// continuation line set aside (and one space after it).
fn strip_margins(source: &str, start: usize, end: usize) -> Decoded {
    let mut decoded = Decoded {
        text: String::with_capacity(end - start),
        places: Vec::with_capacity(end - start),
        start: start as u64,
        end: end as u64,
    };
    let body = &source[start..end];
    let mut offset = 0;
    for line in body.split_inclusive('\n') {
        let mut skip = 0;
        if offset > 0 {
            let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
            let rest = &line[indent..];
            if rest.starts_with('*') && !rest.starts_with("*/") {
                skip = indent + 1;
                if line[skip..].starts_with(' ') {
                    skip += 1;
                }
            }
        }
        decoded.copy(&line[skip..], (start + offset + skip) as u64);
        offset += line.len();
    }
    decoded
}

/// A comment marker token.
fn marker(builder: &mut TreeBuilder, start: usize, end: usize) -> Result<NodeId, String> {
    builder
        .push_leaf(
            NodeType::TOKEN,
            Span::new(start as u64, end as u64).expect("ordered"),
            vec![(
                "kind".to_string(),
                AttributeValue::Text(TokenKind::Symbol.as_str().to_string()),
            )],
        )
        .map_err(|_| "tree too large".to_string())
}

/// Asks `reader` for a tree of `content` and grafts its body over the source
/// `decoded` came from, or leaves the builder as it was.
fn graft(
    builder: &mut TreeBuilder,
    reader: &dyn ContentReader,
    content: &Content<'_>,
    decoded: &Decoded,
) -> Result<Option<NodeId>, String> {
    if content.text.is_empty() {
        return Ok(None);
    }
    let Some(tree) = reader.read(content) else {
        return Ok(None);
    };
    let (Some(body), Some(language)) = (tree.body(), tree.node(tree.root()).attribute("language"))
    else {
        return Ok(None);
    };
    if !tiles(&tree, body, content.text.len()) {
        return Ok(None);
    }
    let mark = builder.len();
    match builder.graft_mapped(
        &tree,
        body,
        &|at| decoded.place(at),
        vec![
            ("language".to_string(), language.clone()),
            (
                "content_role".to_string(),
                AttributeValue::Text(content.role.as_str().to_string()),
            ),
        ],
    ) {
        Ok(id) => Ok(Some(id)),
        Err(_) => {
            builder.truncate(mark);
            Ok(None)
        }
    }
}

/// Whether the leaves under `body` cover `0..len` in order, each byte once.
fn tiles(tree: &Tree, body: uast_core::NodeId, len: usize) -> bool {
    let mut at = 0u64;
    for id in tree.subtree_ids(body) {
        let node = tree.node(id);
        if !node.is_leaf() || node.span.is_empty() {
            continue;
        }
        if node.span.start != at {
            return false;
        }
        at = node.span.end;
    }
    at == len as u64 && tree.node(body).span == Span::new(0, len as u64).expect("ordered")
}

/// The escape sequences of `host` inside `start..end`, in order, however
/// deeply the grammar nests them (Python puts them inside `string_content`).
fn collect_escapes(host: Cst<'_>, start: usize, end: usize, out: &mut Vec<(usize, usize)>) {
    let mut cursor = host.walk();
    for child in host.children(&mut cursor) {
        if child.end_byte() <= start || child.start_byte() >= end {
            continue;
        }
        if child.kind() == "escape_sequence" {
            out.push((child.start_byte(), child.end_byte()));
        } else if child.child_count() > 0 {
            collect_escapes(child, start, end, out);
        }
    }
}

/// The decoded text of `source[start..end]`, given its escape sequences.
fn decode(source: &str, start: usize, end: usize, escapes: &[(usize, usize)]) -> Decoded {
    let mut decoded = Decoded {
        text: String::new(),
        places: Vec::new(),
        start: start as u64,
        end: end as u64,
    };
    let mut changed = false;
    let mut at = start;
    for &(from, to) in escapes {
        decoded.copy(&source[at..from], at as u64);
        let written = &source[from..to];
        match unescape(written) {
            Some(value) => {
                changed |= value != written;
                decoded.push(&value, from as u64);
            }
            None => decoded.copy(written, from as u64),
        }
        at = to;
    }
    decoded.copy(&source[at..end], at as u64);
    if !changed {
        decoded.places.clear();
    }
    decoded
}

/// The value of one escape sequence, or `None` when it has no single
/// language-neutral value (a byte above ASCII, a named character), in which
/// case it is kept as written.
pub(crate) fn unescape(escape: &str) -> Option<String> {
    let body = escape.strip_prefix('\\')?;
    let mut chars = body.chars();
    let first = chars.next()?;
    let rest = chars.as_str();
    let ascii = |value: u32| (value < 0x80).then(|| char::from_u32(value)).flatten();
    let single = match first {
        '\n' | '\r' if rest.trim_start_matches('\n').is_empty() => return Some(String::new()),
        'n' if rest.is_empty() => '\n',
        't' if rest.is_empty() => '\t',
        'r' if rest.is_empty() => '\r',
        'a' if rest.is_empty() => '\u{07}',
        'b' if rest.is_empty() => '\u{08}',
        'f' if rest.is_empty() => '\u{0C}',
        'v' if rest.is_empty() => '\u{0B}',
        'e' if rest.is_empty() => '\u{1B}',
        '\\' | '\'' | '"' | '?' | '`' | '$' if rest.is_empty() => first,
        'x' => ascii(u32::from_str_radix(rest, 16).ok()?)?,
        'u' | 'U' => {
            let hex = rest
                .strip_prefix('{')
                .and_then(|r| r.strip_suffix('}'))
                .unwrap_or(rest);
            char::from_u32(u32::from_str_radix(hex, 16).ok()?)?
        }
        '0'..='7' => ascii(u32::from_str_radix(body, 8).ok()?)?,
        _ => return None,
    };
    Some(single.to_string())
}

/// Whether the string `node` is a docstring: the first statement of a module,
/// class or function body.
fn is_docstring(node: Cst<'_>) -> bool {
    let Some(statement) = node.parent().filter(|p| p.kind() == "expression_statement") else {
        return false;
    };
    let Some(body) = statement.parent() else {
        return false;
    };
    let opens_body = match body.kind() {
        "module" => true,
        "block" => body.parent().is_some_and(|owner| {
            matches!(owner.kind(), "function_definition" | "class_definition")
        }),
        _ => false,
    };
    opens_body
        && body
            .named_child(0)
            .is_some_and(|first| first.id() == statement.id())
}

/// The callee of the call a string is a direct argument of.
fn callee(node: Cst<'_>) -> Option<Cst<'_>> {
    let mut parent = node.parent()?;
    if parent.kind() == "concatenated_string" {
        parent = parent.parent()?;
    }
    match parent.kind() {
        "argument_list" | "arguments" => {
            let call = parent.parent()?;
            match call.kind() {
                "call" | "call_expression" | "new_expression" => call
                    .child_by_field_name("function")
                    .or_else(|| call.child_by_field_name("constructor")),
                "method_invocation" => call.child_by_field_name("name"),
                _ => None,
            }
        }
        "token_tree" => {
            let call = parent.parent()?;
            (call.kind() == "macro_invocation")
                .then(|| call.child_by_field_name("macro"))
                .flatten()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{comment_markers, unescape};

    #[test]
    fn escapes_decode_to_their_values() {
        assert_eq!(unescape("\\n").as_deref(), Some("\n"));
        assert_eq!(unescape("\\\"").as_deref(), Some("\""));
        assert_eq!(unescape("\\x41").as_deref(), Some("A"));
        assert_eq!(unescape("\\u{41}").as_deref(), Some("A"));
        assert_eq!(unescape("\\u00e9").as_deref(), Some("é"));
        assert_eq!(unescape("\\101").as_deref(), Some("A"));
        assert_eq!(unescape("\\\n").as_deref(), Some(""));
        assert_eq!(
            unescape("\\xff"),
            None,
            "a byte above ASCII stays as written"
        );
        assert_eq!(unescape("\\N{BULLET}"), None);
    }

    #[test]
    fn comment_markers_are_found() {
        let line = comment_markers("// hello").unwrap();
        assert_eq!((line.open, line.close), ("//", ""));
        let doc = comment_markers("/** Docs. */").unwrap();
        assert_eq!(
            (doc.open, doc.close, doc.documentation),
            ("/**", "*/", true)
        );
        let hash = comment_markers("# note").unwrap();
        assert_eq!(hash.open, "#");
        assert!(comment_markers("/**/").is_none());
        assert!(comment_markers("//").is_none());
    }
}
