use std::rc::Rc;
use uast_core::{AttributeValue, Tree};

/// What a token of a preprocessed translation unit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Identifier,
    Number,
    Character,
    String,
    Punctuator,
    Other,
}

/// A token of a preprocessed translation unit, with where it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub text: Rc<str>,
    /// The file it was written in: an index into the unit's files.
    pub file: u32,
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
    let text = |node: &uast_core::Node, key: &str| match node.attribute(key) {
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
        let kind = match text(node, "syntax_kind").as_deref() {
            Some("identifier") => TokenKind::Identifier,
            Some("number") => TokenKind::Number,
            Some("character") => TokenKind::Character,
            Some("string") => TokenKind::String,
            Some("punctuator") => TokenKind::Punctuator,
            _ => TokenKind::Other,
        };
        out.push(Token {
            kind,
            text: Rc::from(text(node, "text").unwrap_or_default()),
            file: number(node, "file"),
            at: number(node, "at"),
        });
    }
    out
}
