use crate::Error;
use uast_core::{AttributeKey, AttributeValue, NodeId, Span, Tree};

/// A parsed file and the text its spans index.
#[derive(Clone, Copy)]
pub(crate) struct SourceTree<'a> {
    pub tree: &'a Tree,
    pub source: &'a str,
}

impl<'a> SourceTree<'a> {
    pub fn kind(&self, n: NodeId) -> &'a str {
        self.tree
            .node(n)
            .attribute(AttributeKey::SyntaxKind)
            .and_then(AttributeValue::as_text)
            .unwrap_or("")
    }

    pub fn text(&self, n: NodeId) -> &'a str {
        let s = self.tree.node(n).span;
        &self.source[s.start as usize..s.end as usize]
    }

    pub fn span(&self, n: NodeId) -> Span {
        self.tree.node(n).span
    }

    pub(crate) fn named(&self, n: NodeId) -> bool {
        self.tree.node(n).attribute(AttributeKey::SyntaxNamed) == Some(&AttributeValue::Flag(true))
    }

    pub(crate) fn field_of(&self, n: NodeId) -> Option<&'a str> {
        self.tree
            .node(n)
            .attribute(AttributeKey::SyntaxField)
            .and_then(AttributeValue::as_text)
    }

    /// Whether `n` is a comment or a backslash ending a line, which may
    /// stand anywhere and mean nothing to the program.
    fn extra(&self, n: NodeId) -> bool {
        matches!(self.kind(n), "comment" | "line_continuation")
    }

    /// Named children, without comments and line continuations.
    pub fn children(&self, n: NodeId) -> Vec<NodeId> {
        self.tree
            .node(n)
            .children
            .iter()
            .copied()
            .filter(|&c| self.named(c) && !self.extra(c) && !self.kind(c).is_empty())
            .collect()
    }

    /// Every child with a grammar kind, named or not.
    pub fn all_children(&self, n: NodeId) -> Vec<NodeId> {
        self.tree
            .node(n)
            .children
            .iter()
            .copied()
            .filter(|&c| !self.kind(c).is_empty() && !self.extra(c))
            .collect()
    }

    pub fn field(&self, n: NodeId, name: &str) -> Option<NodeId> {
        self.fields(n, name).into_iter().next()
    }

    pub fn fields(&self, n: NodeId, name: &str) -> Vec<NodeId> {
        self.tree
            .node(n)
            .children
            .iter()
            .copied()
            .filter(|&c| self.field_of(c) == Some(name))
            .collect()
    }

    pub fn required(&self, n: NodeId, name: &str) -> Result<NodeId, Error> {
        self.field(n, name)
            .ok_or_else(|| self.error(n, &format!("{} without {name}", self.kind(n))))
    }

    /// The named children that are not in any field.
    pub fn unfielded(&self, n: NodeId) -> Vec<NodeId> {
        self.children(n)
            .into_iter()
            .filter(|&c| self.field_of(c).is_none())
            .collect()
    }

    pub fn error(&self, n: NodeId, message: &str) -> Error {
        let start = self.tree.node(n).span.start as usize;
        let before = &self.source[..start.min(self.source.len())];
        let line = before.matches('\n').count() + 1;
        let column = before.len() - before.rfind('\n').map_or(0, |i| i + 1) + 1;
        Error {
            line,
            column,
            message: message.to_string(),
        }
    }
}
