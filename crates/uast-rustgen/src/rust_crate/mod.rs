//! A Rust crate as a UAST, and its rendering to source files.
//!
//! The crate is one tree: a `crate` node whose children are `file` nodes, each
//! holding either a Rust `source_file` syntax tree or the text of a non-Rust
//! file (the manifest). Rust nodes carry the attributes the tree-sitter bridge
//! gives a parsed Rust file (`syntax_kind`, `syntax_field`, `syntax_named`),
//! and every leaf carries its token `text`, since a built tree has no source
//! to point into. Rendering prints the leaves; [`render`] then parses each
//! rendered Rust file again and requires the same syntax tree back, so the
//! files on disk are exactly the tree that was built.
use crate::failure::{Context, Result};
use crate::{Error, bail, ensure};
use uast_core::{
    AttributeKey, AttributeName, AttributeValue, NodeId, NodeType, Span, Tree, TreeBuilder, Uast,
};

mod cargo_feature;
mod cfg_predicate;
mod crate_merge;
mod file_content;
mod file_content_read;
mod item_key;
mod krate;
mod merged_file;
mod read_file;
mod syntax;
mod target;
mod target_arch;
mod target_os;
mod variant;

pub use cargo_feature::CargoFeature;
pub use cfg_predicate::CfgPredicate;
pub use crate_merge::CrateMerge;
pub use file_content::FileContent;
use file_content_read::FileContentRead;
use item_key::ItemKey;
pub use krate::Crate;
use merged_file::MergedFile;
use read_file::ReadFile;
pub use syntax::Syntax;
pub use target::Target;
pub use target_arch::TargetArch;
pub use target_os::TargetOs;
use variant::Variant;

fn text(value: &str) -> AttributeValue {
    AttributeValue::Text(value.into())
}

fn push_syntax(builder: &mut TreeBuilder, syntax: &Syntax) -> Result<NodeId> {
    let children = syntax
        .children
        .iter()
        .map(|child| push_syntax(builder, child))
        .collect::<Result<Vec<_>>>()?;
    let mut attributes = vec![
        AttributeKey::SyntaxKind.text(&syntax.kind),
        AttributeKey::SyntaxNamed.flag(syntax.named),
    ];
    if let Some(field) = &syntax.field {
        attributes.push(AttributeKey::SyntaxField.text(field));
    }
    if let Some(token) = &syntax.text {
        ensure!(syntax.children.is_empty(), "a Rust token has no children");
        attributes.push(AttributeKey::Text.text(token));
    }
    Ok(builder.push(NodeType::GROUP, Span::EMPTY, attributes, &children)?)
}

fn attribute(tree: &Tree, node: NodeId, key: impl AttributeName) -> Option<&str> {
    tree.node(node)
        .attribute(key)
        .and_then(AttributeValue::as_text)
}

/// Parses a Rust source file into the syntax tree items are built from.
pub(crate) fn rust_syntax(source: &str) -> Result<Syntax> {
    let uast = uast_treesitter::parse_rust(source)
        .map_err(|error| Error::Lowering(format!("helper Rust does not parse: {error}")))?;
    let Uast::Tree(tree) = uast else {
        bail!("parsed Rust source is not a tree");
    };
    let body = tree.body().context("parsed Rust source has no body")?;
    fn convert(tree: &Tree, source: &str, node: NodeId) -> Option<Syntax> {
        let kind = attribute(tree, node, AttributeKey::SyntaxKind)?;
        let named = tree.node(node).attribute(AttributeKey::SyntaxNamed)
            == Some(&AttributeValue::Flag(true));
        let field = attribute(tree, node, AttributeKey::SyntaxField).map(str::to_string);
        let children: Vec<Syntax> = tree
            .node(node)
            .children
            .iter()
            .filter_map(|&child| convert(tree, source, child))
            .collect();
        let span = tree.node(node).span;
        let text = (children.is_empty() && !span.is_empty())
            .then(|| source[span.start as usize..span.end as usize].to_string());
        let mut syntax = Syntax::node(kind, children);
        syntax.named = named;
        syntax.field = field;
        syntax.text = text;
        Some(syntax)
    }
    convert(&tree, source, body).context("parsed Rust source has no syntax")
}

/// Prints the tokens under `node`, one space apart and a line break after
/// each brace, semicolon and line comment. Every Rust token the lowering builds survives
/// separation by whitespace, so the spacing cannot change what the text
/// means; the exceptions are a label's quote, printed against its name, and
/// a string literal, whose parts are its text and are printed as they are.
fn print(tree: &Tree, node: NodeId, out: &mut String) {
    let children = &tree.node(node).children;
    let literal = attribute(tree, node, AttributeKey::SyntaxKind) == Some("string_literal");
    if children.is_empty() || literal {
        let mut token = String::new();
        text_under(tree, node, &mut token);
        // A label is `'` and its name with nothing between.
        if !out.is_empty() && !out.ends_with('\n') && !out.ends_with('\'') {
            out.push(' ');
        }
        out.push_str(&token);
        // A line comment runs to the end of its line, so one ends it.
        let line_comment = attribute(tree, node, AttributeKey::SyntaxKind) == Some("line_comment");
        if line_comment || !literal && matches!(token.as_str(), "{" | "}" | ";") {
            out.push('\n');
        }
        return;
    }
    for &child in children {
        print(tree, child, out);
    }
}

/// The text of the tokens under `node`, with nothing between them.
fn text_under(tree: &Tree, node: NodeId, out: &mut String) {
    let children = &tree.node(node).children;
    if children.is_empty() {
        out.push_str(attribute(tree, node, AttributeKey::Text).unwrap_or(""));
    }
    for &child in children {
        text_under(tree, child, out);
    }
}

/// The syntax nodes under `node` in pre-order, as (kind, field, named),
/// skipping whitespace and comments: what a rendering must parse back to.
fn shape(tree: &Tree, node: NodeId, out: &mut Vec<(String, Option<String>, bool)>) {
    if let Some(kind) = attribute(tree, node, AttributeKey::SyntaxKind) {
        if kind == "line_comment" || kind == "block_comment" {
            return;
        }
        out.push((
            kind.to_string(),
            attribute(tree, node, AttributeKey::SyntaxField).map(str::to_string),
            tree.node(node).attribute(AttributeKey::SyntaxNamed)
                == Some(&AttributeValue::Flag(true)),
        ));
    }
    for &child in &tree.node(node).children {
        shape(tree, child, out);
    }
}

/// Renders a crate tree to (path, contents) files. Each Rust file is parsed
/// back and must give the same syntax tree that was rendered.
pub fn render(tree: &Tree) -> Result<Vec<(String, String)>> {
    let krate = tree.body().context("crate tree has no body")?;
    ensure!(
        attribute(tree, krate, AttributeKey::Kind) == Some("crate"),
        "not a crate tree"
    );
    let mut files = vec![];
    for &file in &tree.node(krate).children {
        let path = attribute(tree, file, "path")
            .context("crate file without a path")?
            .to_string();
        let &[body] = tree.node(file).children.as_slice() else {
            bail!("crate file {path} must hold exactly one node");
        };
        if attribute(tree, body, AttributeKey::SyntaxKind).is_none() {
            files.push((
                path,
                attribute(tree, body, AttributeKey::Text)
                    .unwrap_or("")
                    .to_string(),
            ));
            continue;
        }
        let mut source = String::new();
        print(tree, body, &mut source);
        let parsed = uast_treesitter::parse_rust(&source)
            .map_err(|e| Error::Lowering(format!("rendered {path} does not parse as Rust: {e}")))?;
        let Uast::Tree(reparsed) = &parsed else {
            bail!("rendered {path} does not parse as Rust");
        };
        let mut expected = vec![];
        shape(tree, body, &mut expected);
        let mut actual = vec![];
        shape(reparsed, reparsed.root(), &mut actual);
        if expected != actual {
            let at = expected
                .iter()
                .zip(&actual)
                .position(|(a, b)| a != b)
                .unwrap_or(expected.len().min(actual.len()));
            bail!(
                "internal error: rendered {path} parses to a different Rust syntax tree at node {at}: \
                 built {:?}, parsed {:?}\n{source}",
                expected.get(at),
                actual.get(at),
            );
        }
        files.push((path, source));
    }
    Ok(files)
}
