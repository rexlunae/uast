//! The preprocessor as a language: a file read into its own syntax tree, a
//! `preprocessing_file` of text lines, directives and conditionals, before
//! anything is expanded or included.
//!
//! - A `text_line` holds the tokens of one line that is not a directive.
//! - A `directive` holds one directive line, `#` included; its `directive`
//!   attribute is its name (`define`, `include`, ...), empty for the null
//!   directive.
//! - A `conditional` holds a `branch` for each of `#if` (or `#ifdef`,
//!   `#ifndef`), `#elif` and its relatives, and `#else`, each the directive
//!   that opens it followed by its lines; then the `#endif` directive. Its
//!   `closed` flag says whether that `#endif` is there.
//!
//! Every token is a leaf with its span in the file and its `syntax_kind`
//! (`identifier`, `number`, `character`, `string`, `punctuator`,
//! `header_name` or `other`). A token whose bytes hold a line splice keeps
//! its spelling in `spelling`; one with whitespace before it on its line has
//! the `space` flag.
use crate::lexer::{self, Kind, Origin, Token};
use std::rc::Rc;
use uast_core::{AttributeValue, NodeId, NodeType, Span, Tree, TreeBuilder, TreeError};

/// The language of a preprocessor syntax tree.
pub const LANGUAGE: &str = "code:c-preprocessor";

pub(crate) fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Ident => "identifier",
        Kind::Number => "number",
        Kind::Char => "character",
        Kind::Str => "string",
        Kind::Punct => "punctuator",
        Kind::HeaderName => "header_name",
        Kind::Other | Kind::Placemarker => "other",
    }
}

fn kind_of(name: &str) -> Kind {
    match name {
        "identifier" => Kind::Ident,
        "number" => Kind::Number,
        "character" => Kind::Char,
        "string" => Kind::Str,
        "punctuator" => Kind::Punct,
        "header_name" => Kind::HeaderName,
        _ => Kind::Other,
    }
}

fn text(key: &str, value: &str) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Text(value.to_string()))
}

/// Reads one file of C or C++ source as the preprocessor's language.
pub fn parse(source: &[u8]) -> Result<Tree, TreeError> {
    let tokens = lexer::lex(source, 0);
    let mut lines: Vec<&[Token]> = vec![];
    let mut start = 0;
    for i in 1..=tokens.len() {
        if i == tokens.len() || tokens[i].line_start {
            if start < i {
                lines.push(&tokens[start..i]);
            }
            start = i;
        }
    }
    let mut b = TreeBuilder::new();
    let mut at = 0;
    let (items, _) = items(&mut b, source, &lines, &mut at, false)?;
    let body = group(&mut b, "preprocessing_file", vec![], &items)?;
    let span = b.span_of(body).unwrap_or(Span::EMPTY);
    let root = b.push(
        NodeType::ROOT,
        span,
        vec![text("language", LANGUAGE)],
        &[body],
    )?;
    b.finish(root)
}

fn group(
    b: &mut TreeBuilder,
    kind: &str,
    mut attributes: Vec<(String, AttributeValue)>,
    children: &[NodeId],
) -> Result<NodeId, TreeError> {
    let span = match (children.first(), children.last()) {
        (Some(&first), Some(&last)) => {
            let (first, last) = (b.span_of(first).unwrap(), b.span_of(last).unwrap());
            Span::new(first.start, last.end).unwrap_or(Span::EMPTY)
        }
        _ => Span::EMPTY,
    };
    attributes.push(text("syntax_kind", kind));
    b.push(NodeType::GROUP, span, attributes, children)
}

fn line(b: &mut TreeBuilder, source: &[u8], tokens: &[Token]) -> Result<Vec<NodeId>, TreeError> {
    tokens
        .iter()
        .map(|t| {
            let span = Span::new(t.origin.offset as u64, t.end as u64).unwrap_or(Span::EMPTY);
            let mut attributes = vec![text("syntax_kind", kind_name(t.kind))];
            if source.get(t.origin.offset as usize..t.end as usize) != Some(t.text.as_bytes()) {
                attributes.push(text("spelling", &t.text));
            }
            if t.space {
                attributes.push(("space".into(), AttributeValue::Flag(true)));
            }
            b.push_leaf(NodeType::TOKEN, span, attributes)
        })
        .collect()
}

/// The name of a directive line, if it is one.
fn directive_name(tokens: &[Token]) -> Option<&str> {
    if !tokens.first()?.punct("#") {
        return None;
    }
    Some(tokens.get(1).map_or("", |t| &*t.text))
}

fn directive(b: &mut TreeBuilder, source: &[u8], tokens: &[Token]) -> Result<NodeId, TreeError> {
    let name = directive_name(tokens).unwrap_or("");
    let leaves = line(b, source, tokens)?;
    group(b, "directive", vec![text("directive", name)], &leaves)
}

/// Lines from `lines[*at]` on. Nested inside a conditional, stops before a
/// line that continues or closes it and gives its index.
fn items(
    b: &mut TreeBuilder,
    source: &[u8],
    lines: &[&[Token]],
    at: &mut usize,
    nested: bool,
) -> Result<(Vec<NodeId>, Option<usize>), TreeError> {
    let mut out = vec![];
    while *at < lines.len() {
        let tokens = lines[*at];
        match directive_name(tokens) {
            Some("if" | "ifdef" | "ifndef") => {
                *at += 1;
                let mut head = directive(b, source, tokens)?;
                let mut children = vec![];
                let mut closed = false;
                loop {
                    let (inner, stop) = items(b, source, lines, at, true)?;
                    let mut branch = vec![head];
                    branch.extend(inner);
                    children.push(group(b, "branch", vec![], &branch)?);
                    let Some(stop) = stop else { break };
                    *at += 1;
                    let line = lines[stop];
                    if directive_name(line) == Some("endif") {
                        children.push(directive(b, source, line)?);
                        closed = true;
                        break;
                    }
                    head = directive(b, source, line)?;
                }
                out.push(group(
                    b,
                    "conditional",
                    vec![("closed".into(), AttributeValue::Flag(closed))],
                    &children,
                )?);
            }
            Some("elif" | "elifdef" | "elifndef" | "else" | "endif") if nested => {
                return Ok((out, Some(*at)));
            }
            Some(_) => {
                out.push(directive(b, source, tokens)?);
                *at += 1;
            }
            None => {
                let leaves = line(b, source, tokens)?;
                out.push(group(b, "text_line", vec![], &leaves)?);
                *at += 1;
            }
        }
    }
    Ok((out, None))
}

/// Reads a tree made by [`parse`].
pub(crate) struct Reader {
    pub(crate) tree: Rc<Tree>,
    pub(crate) source: Rc<[u8]>,
    pub(crate) file: u32,
}

impl Reader {
    pub(crate) fn kind(&self, n: NodeId) -> &str {
        self.text_attribute(n, "syntax_kind").unwrap_or("")
    }

    pub(crate) fn text_attribute(&self, n: NodeId, key: &str) -> Option<&str> {
        self.tree
            .node(n)
            .attribute(key)
            .and_then(AttributeValue::as_text)
    }

    pub(crate) fn flag(&self, n: NodeId, key: &str) -> bool {
        self.tree.node(n).attribute(key) == Some(&AttributeValue::Flag(true))
    }

    pub(crate) fn children(&self, n: NodeId) -> &[NodeId] {
        &self.tree.node(n).children
    }

    /// The file's top-level items.
    pub(crate) fn body(&self) -> NodeId {
        self.children(self.tree.root())[0]
    }

    /// The tokens of a `text_line` or `directive`.
    pub(crate) fn tokens(&self, n: NodeId) -> Vec<Token> {
        self.children(n)
            .iter()
            .enumerate()
            .map(|(i, &leaf)| {
                let node = self.tree.node(leaf);
                let text = match self.text_attribute(leaf, "spelling") {
                    Some(spelling) => spelling.to_string(),
                    None => String::from_utf8_lossy(
                        &self.source[node.span.start as usize..node.span.end as usize],
                    )
                    .into_owned(),
                };
                Token {
                    kind: kind_of(self.kind(leaf)),
                    text: Rc::from(text),
                    space: self.flag(leaf, "space"),
                    line_start: i == 0,
                    origin: Origin {
                        file: self.file,
                        offset: node.span.start as u32,
                    },
                    end: node.span.end as u32,
                    hide: None,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline(tree: &Tree, n: NodeId, out: &mut String) {
        let node = tree.node(n);
        let kind = node
            .attribute("syntax_kind")
            .and_then(AttributeValue::as_text)
            .unwrap_or("?");
        if node.node_type == NodeType::TOKEN {
            return;
        }
        out.push_str(kind);
        if let Some(name) = node
            .attribute("directive")
            .and_then(AttributeValue::as_text)
        {
            out.push_str(&format!(":{name}"));
        }
        let groups: Vec<_> = node
            .children
            .iter()
            .filter(|&&c| tree.node(c).node_type != NodeType::TOKEN)
            .collect();
        if !groups.is_empty() {
            out.push('(');
            for (i, &&c) in groups.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                outline(tree, c, out);
            }
            out.push(')');
        }
    }

    #[test]
    fn a_file_is_lines_directives_and_conditionals() {
        let source = b"#include <a.h>\n#define X 1\nint x;\n#if X\na\n#elif Y\n#ifdef Z\nz\n#endif\n#else\nc\n#endif\n#\n";
        let tree = parse(source).unwrap();
        assert_eq!(
            tree.node(tree.root())
                .attribute("language")
                .and_then(AttributeValue::as_text),
            Some(LANGUAGE)
        );
        let mut out = String::new();
        outline(&tree, tree.root(), &mut out);
        assert_eq!(
            out,
            "?(preprocessing_file(directive:include directive:define text_line \
             conditional(branch(directive:if text_line) branch(directive:elif \
             conditional(branch(directive:ifdef text_line) directive:endif)) \
             branch(directive:else text_line) directive:endif) directive:))"
        );
        // Every token is a leaf spanning its bytes.
        let reader = Reader {
            tree: Rc::new(tree),
            source: Rc::from(&source[..]),
            file: 0,
        };
        let first = reader.children(reader.body())[0];
        let texts: Vec<String> = reader
            .tokens(first)
            .iter()
            .map(|t| t.text.to_string())
            .collect();
        assert_eq!(texts, ["#", "include", "<a.h>"]);
    }

    #[test]
    fn an_unclosed_conditional_is_marked() {
        let tree = parse(b"#if 1\nx\n").unwrap();
        let reader = Reader {
            tree: Rc::new(tree),
            source: Rc::from(&b"#if 1\nx\n"[..]),
            file: 0,
        };
        let conditional = reader.children(reader.body())[0];
        assert_eq!(reader.kind(conditional), "conditional");
        assert!(!reader.flag(conditional, "closed"));
    }
}
