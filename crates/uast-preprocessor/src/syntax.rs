//! The preprocessor as a language, read in one pass with the C or C++ it
//! carries: a file becomes a `preprocessing_file` of text, directives and
//! conditionals, before anything is expanded or included.
//!
//! - A `text` holds a run of lines that are not directives. Its child is the
//!   C or C++ those lines are, an embedded subtree whose top node names its
//!   `language` (spec 0001 §4.3). When the lines are not C or C++ on their
//!   own (half of a declaration split by a conditional, or broken code kept
//!   in a `#if 0`), the child is an `unparsed_text` string instead. That is
//!   a legitimate child, not an error: the preprocessor's two levels only
//!   meet at the token. Its `space` flag says whether whitespace comes
//!   before its first token.
//! - A `directive` holds one directive line, `#` included; its `directive`
//!   attribute is its name (`define`, `include`, ...), empty for the null
//!   directive.
//! - A `conditional` holds a `branch` for each of `#if` (or `#ifdef`,
//!   `#ifndef`), `#elif` and its relatives, and `#else`, each the directive
//!   that opens it followed by its items; then the `#endif` directive. Its
//!   `closed` flag says whether that `#endif` is there.
//!
//! Every directive token is a leaf with its span in the file and its
//! `syntax_kind` (`identifier`, `number`, `character`, `string`,
//! `punctuator`, `header_name` or `other`). A token whose bytes hold a line
//! splice keeps its spelling in `spelling`; one with whitespace before it on
//! its line has the `space` flag.
mod lossless;
mod node_kind;
mod open_conditional;

pub(crate) use node_kind::NodeKind;

use crate::lexer::{self, Kind, Origin, Token};
use lossless::Lossless;
use open_conditional::OpenConditional;
use std::rc::Rc;
use uast_core::{AttributeValue, NodeId, NodeType, Span, Tree, TreeBuilder, TreeError};
use uast_treesitter::{CFamilyLanguage, spine_from_cst};

/// The language of a preprocessor syntax tree.
pub const LANGUAGE: &str = "code:c-preprocessor";

fn text(key: &str, value: &str) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Text(value.to_string()))
}

/// Reads one file of C or C++ source as the preprocessor's language, with
/// the text between its directives read as `language`.
pub fn parse(source: &[u8], language: CFamilyLanguage) -> Result<Tree, TreeError> {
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
    let mut reader = Embedded::new(language);
    let mut b = TreeBuilder::new();
    let items = items(&mut b, source, &lines, &mut reader)?;
    let body = group(&mut b, NodeKind::PreprocessingFile, vec![], &items)?;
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
    kind: NodeKind,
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
    attributes.push(text("syntax_kind", kind.name()));
    b.push(NodeType::GROUP, span, attributes, children)
}

fn line(b: &mut TreeBuilder, source: &[u8], tokens: &[Token]) -> Result<Vec<NodeId>, TreeError> {
    tokens
        .iter()
        .map(|t| {
            let span = Span::new(t.origin.offset as u64, t.end as u64).unwrap_or(Span::EMPTY);
            let mut attributes = vec![text("syntax_kind", NodeKind::Token(t.kind).name())];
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
    group(
        b,
        NodeKind::Directive,
        vec![text("directive", name)],
        &leaves,
    )
}

/// The parser for the C or C++ between directives.
struct Embedded {
    language: CFamilyLanguage,
    parser: Option<tree_sitter::Parser>,
}

impl Embedded {
    fn new(language: CFamilyLanguage) -> Self {
        let mut parser = tree_sitter::Parser::new();
        let parser = parser
            .set_language(&language.grammar())
            .is_ok()
            .then_some(parser);
        Embedded { language, parser }
    }

    /// `source[start..end]` read as C or C++ and grafted over those bytes,
    /// or `None` when it is not that on its own.
    fn read(
        &mut self,
        b: &mut TreeBuilder,
        source: &[u8],
        start: usize,
        end: usize,
    ) -> Option<NodeId> {
        let code = std::str::from_utf8(&source[start..end]).ok()?;
        let cst = self.parser.as_mut()?.parse(code, None)?;
        let root = cst.root_node();
        if root.has_error() {
            return None;
        }
        let dialect = self.language.source_language();
        let tree = spine_from_cst(root, &dialect, &Lossless, code).ok()?;
        let body = tree.body()?;
        b.graft(
            &tree,
            body,
            start as u64,
            vec![text("language", &dialect.to_string())],
        )
        .ok()
    }
}

/// A `text` for `lines`: the C or C++ they hold, or else their bytes.
fn text_run(
    b: &mut TreeBuilder,
    source: &[u8],
    lines: &[&[Token]],
    embedded: &mut Embedded,
) -> Result<NodeId, TreeError> {
    let first = &lines[0][0];
    let (start, end) = (
        first.origin.offset as usize,
        lines[lines.len() - 1].last().map_or(0, |t| t.end as usize),
    );
    let child = match embedded.read(b, source, start, end) {
        Some(code) => code,
        None => {
            let span = Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY);
            b.push_leaf(
                NodeType::STRING,
                span,
                vec![text("syntax_kind", NodeKind::Unparsed.name())],
            )?
        }
    };
    let mut attributes = vec![];
    if first.space {
        attributes.push(("space".into(), AttributeValue::Flag(true)));
    }
    group(b, NodeKind::Text, attributes, &[child])
}

/// The items of a file. Conditionals are built on an explicit stack, so
/// nesting depth costs no call stack.
fn items(
    b: &mut TreeBuilder,
    source: &[u8],
    lines: &[&[Token]],
    embedded: &mut Embedded,
) -> Result<Vec<NodeId>, TreeError> {
    let mut top = vec![];
    let mut open: Vec<OpenConditional> = vec![];
    let mut at = 0;
    while at < lines.len() {
        let tokens = lines[at];
        let Some(name) = directive_name(tokens) else {
            let from = at;
            while at < lines.len() && directive_name(lines[at]).is_none() {
                at += 1;
            }
            let run = text_run(b, source, &lines[from..at], embedded)?;
            open.last_mut().map_or(&mut top, |o| &mut o.items).push(run);
            continue;
        };
        at += 1;
        match name {
            "if" | "ifdef" | "ifndef" => {
                let head = directive(b, source, tokens)?;
                open.push(OpenConditional {
                    branches: vec![],
                    head,
                    items: vec![],
                });
            }
            "elif" | "elifdef" | "elifndef" | "else" if !open.is_empty() => {
                let head = directive(b, source, tokens)?;
                let o = open.last_mut().expect("open");
                let branch = close_branch(b, o)?;
                o.branches.push(branch);
                o.head = head;
            }
            "endif" if !open.is_empty() => {
                let endif = directive(b, source, tokens)?;
                let mut o = open.pop().expect("open");
                let branch = close_branch(b, &mut o)?;
                o.branches.extend([branch, endif]);
                let conditional = conditional(b, o.branches, true)?;
                open.last_mut()
                    .map_or(&mut top, |o| &mut o.items)
                    .push(conditional);
            }
            _ => {
                let d = directive(b, source, tokens)?;
                open.last_mut().map_or(&mut top, |o| &mut o.items).push(d);
            }
        }
    }
    while let Some(mut o) = open.pop() {
        let branch = close_branch(b, &mut o)?;
        o.branches.push(branch);
        let conditional = conditional(b, o.branches, false)?;
        open.last_mut()
            .map_or(&mut top, |o| &mut o.items)
            .push(conditional);
    }
    Ok(top)
}

/// The `branch` of `o`'s current head and items.
fn close_branch(b: &mut TreeBuilder, o: &mut OpenConditional) -> Result<NodeId, TreeError> {
    let mut children = vec![o.head];
    children.append(&mut o.items);
    group(b, NodeKind::Branch, vec![], &children)
}

fn conditional(
    b: &mut TreeBuilder,
    children: Vec<NodeId>,
    closed: bool,
) -> Result<NodeId, TreeError> {
    group(
        b,
        NodeKind::Conditional,
        vec![("closed".into(), AttributeValue::Flag(closed))],
        &children,
    )
}

/// Reads a tree made by [`parse`].
pub(crate) struct Reader {
    pub(crate) tree: Rc<Tree>,
    pub(crate) source: Rc<[u8]>,
    pub(crate) file: u32,
}

impl Reader {
    /// What node `n` is; `None` for a node this crate does not make.
    pub(crate) fn kind(&self, n: NodeId) -> Option<NodeKind> {
        self.text_attribute(n, "syntax_kind")
            .and_then(NodeKind::from_name)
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

    /// The tokens of a `text`, read again from its bytes.
    pub(crate) fn text_tokens(&self, n: NodeId) -> Vec<Token> {
        let span = self.tree.node(n).span;
        let mut tokens = lexer::lex_span(
            &self.source,
            span.start as usize,
            span.end as usize,
            self.file,
        );
        if let Some(first) = tokens.first_mut() {
            first.space = self.flag(n, "space");
        }
        tokens
    }

    /// The tokens of a `directive`.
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
                    kind: match self.kind(leaf) {
                        Some(NodeKind::Token(kind)) => kind,
                        _ => Kind::Other,
                    },
                    text: Rc::from(text),
                    space: self.flag(leaf, "space"),
                    line_start: i == 0,
                    origin: Origin {
                        file: self.file,
                        offset: node.span.start as u32,
                    },
                    end: node.span.end as u32,
                    hide: None,
                    from: None,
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
        if kind == "text" {
            let child = tree.node(node.children[0]);
            let language = child
                .attribute("language")
                .and_then(AttributeValue::as_text);
            out.push_str(&format!("[{}]", language.unwrap_or("unparsed")));
            return;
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

    fn outlined(source: &[u8], language: CFamilyLanguage) -> String {
        let tree = parse(source, language).unwrap();
        let mut out = String::new();
        outline(&tree, tree.root(), &mut out);
        out
    }

    #[test]
    fn a_file_is_text_directives_and_conditionals() {
        let source = b"#include <a.h>\n#define X 1\nint x;\nint y;\n#if X\nint a;\n#elif Y\n#ifdef Z\nint z;\n#endif\n#else\nbroken (\n#endif\n#\n";
        let tree = parse(source, CFamilyLanguage::C).unwrap();
        assert_eq!(
            tree.node(tree.root())
                .attribute("language")
                .and_then(AttributeValue::as_text),
            Some(LANGUAGE)
        );
        assert_eq!(
            outlined(source, CFamilyLanguage::C),
            "?(preprocessing_file(directive:include directive:define text[code:c] \
             conditional(branch(directive:if text[code:c]) branch(directive:elif \
             conditional(branch(directive:ifdef text[code:c]) directive:endif)) \
             branch(directive:else text[unparsed]) directive:endif) directive:))"
        );
        let reader = Reader {
            tree: Rc::new(tree),
            source: Rc::from(&source[..]),
            file: 0,
        };
        // A directive's tokens are leaves spanning their bytes.
        let first = reader.children(reader.body())[0];
        let texts: Vec<String> = reader
            .tokens(first)
            .iter()
            .map(|t| t.text.to_string())
            .collect();
        assert_eq!(texts, ["#", "include", "<a.h>"]);
        // Text is C whose leaves cover its lines byte for byte, and its
        // tokens are read again from those bytes.
        let text = reader.children(reader.body())[2];
        let span = reader.tree.node(text).span;
        assert_eq!(
            &source[span.start as usize..span.end as usize],
            b"int x;\nint y;"
        );
        let code = reader.children(text)[0];
        let mut leaves = String::new();
        let mut stack = vec![code];
        while let Some(id) = stack.pop() {
            let node = reader.tree.node(id);
            if node.is_leaf() {
                let s = node.span;
                leaves.push_str(&String::from_utf8_lossy(
                    &source[s.start as usize..s.end as usize],
                ));
            }
            stack.extend(node.children.iter().rev());
        }
        assert_eq!(leaves, "int x;\nint y;");
        let tokens: Vec<(String, u32, bool)> = reader
            .text_tokens(text)
            .iter()
            .map(|t| (t.text.to_string(), t.origin.offset, t.line_start))
            .collect();
        assert_eq!(tokens[0], ("int".to_string(), 27, true));
        assert_eq!(tokens[3], ("int".to_string(), 34, true));
        assert_eq!(tokens.len(), 6);
    }

    #[test]
    fn text_that_is_not_code_on_its_own_stays_a_string() {
        // A declaration split by a conditional: its two halves are not C
        // alone, the member between them is.
        assert_eq!(
            outlined(
                b"struct s {\n#if A\nint a;\n#endif\n};\n",
                CFamilyLanguage::C
            ),
            "?(preprocessing_file(text[unparsed] conditional(branch(directive:if \
             text[code:c]) directive:endif) text[unparsed]))"
        );
        // The same text is read as the unit's language.
        assert_eq!(
            outlined(b"template <class T> void f(T t);\n", CFamilyLanguage::Cpp),
            "?(preprocessing_file(text[code:c++]))"
        );
        assert_eq!(
            outlined(b"template <class T> void f(T t);\n", CFamilyLanguage::C),
            "?(preprocessing_file(text[unparsed]))"
        );
    }

    #[test]
    fn an_unclosed_conditional_is_marked() {
        let tree = parse(b"#if 1\nx\n", CFamilyLanguage::C).unwrap();
        let reader = Reader {
            tree: Rc::new(tree),
            source: Rc::from(&b"#if 1\nx\n"[..]),
            file: 0,
        };
        let conditional = reader.children(reader.body())[0];
        assert_eq!(reader.kind(conditional), Some(NodeKind::Conditional));
        assert!(!reader.flag(conditional, "closed"));
    }

    #[test]
    fn deep_nesting_costs_no_call_stack() {
        let depth = 100_000;
        let mut source = "#if 1\n".repeat(depth);
        source.push_str("int x;\n");
        source.push_str(&"#endif\n".repeat(depth));
        let tree = parse(source.as_bytes(), CFamilyLanguage::C).unwrap();
        let reader = Reader {
            tree: Rc::new(tree),
            source: Rc::from(source.as_bytes()),
            file: 0,
        };
        let mut n = reader.children(reader.body())[0];
        let mut levels = 0;
        while reader.kind(n) == Some(NodeKind::Conditional) {
            assert!(reader.flag(n, "closed"));
            levels += 1;
            let branch = reader.children(n)[0];
            n = reader.children(branch)[1];
        }
        assert_eq!(levels, depth);
        assert_eq!(reader.kind(n), Some(NodeKind::Text));
    }
}
