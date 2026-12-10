use crate::{FileId, TokenKind};
use std::rc::Rc;
use uast_core::{AttributeKey, AttributeValue, Tree};

/// A token of a preprocessed translation unit, with where it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub text: Rc<str>,
    /// The file it was written in.
    pub file: FileId,
    /// Its byte offset in that file.
    pub at: u32,
}

impl Token {
    pub fn is(&self, text: &str) -> bool {
        &*self.text == text
    }

    pub fn is_identifier(&self) -> bool {
        self.kind == TokenKind::Identifier
    }
}

/// The tokens of a preprocessed unit's token tree, in order.
pub fn tokens(tree: &Tree) -> Vec<Token> {
    let Some(body) = tree.body() else {
        return vec![];
    };
    let text = |node: &uast_core::Node, key: AttributeKey| match node.attribute(key) {
        Some(AttributeValue::Text(t)) => Some(t.clone()),
        _ => None,
    };
    let number = |node: &uast_core::Node, key: &str| match node.attribute(key) {
        Some(AttributeValue::Integer(i)) => *i as u32,
        _ => 0,
    };
    let mut out = Vec::with_capacity(tree.node(body).children.len());
    for &id in &tree.node(body).children {
        let node = tree.node(id);
        let kind = match text(node, AttributeKey::SyntaxKind).as_deref() {
            Some("identifier") => TokenKind::Identifier,
            Some("number") => TokenKind::Number,
            Some("character") => TokenKind::Character,
            Some("string") => TokenKind::String,
            Some("punctuator") => TokenKind::Punctuator,
            _ => TokenKind::Other,
        };
        out.push(Token {
            kind,
            text: Rc::from(text(node, AttributeKey::Text).unwrap_or_default()),
            file: FileId(number(node, "file")),
            at: number(node, "at"),
        });
    }
    out
}

/// The tokens of a preprocessed unit's token tree a `#line` directive or
/// line marker moved, by index, from their `line` and `line_name`.
pub(crate) fn presumed_lines(tree: &Tree) -> std::collections::HashMap<usize, crate::PresumedLine> {
    let Some(body) = tree.body() else {
        return Default::default();
    };
    let mut out = std::collections::HashMap::new();
    for (i, &id) in tree.node(body).children.iter().enumerate() {
        let node = tree.node(id);
        let Some(AttributeValue::Integer(line)) = node.attribute("line") else {
            continue;
        };
        let name = match node.attribute("line_name") {
            Some(AttributeValue::Text(t)) => Some(Rc::from(t.as_str())),
            _ => None,
        };
        out.insert(
            i,
            crate::PresumedLine {
                line: *line as u32,
                name,
            },
        );
    }
    out
}
