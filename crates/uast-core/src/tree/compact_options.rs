use serde::{Deserialize, Serialize};

/// What a [`CompactTree`](super::CompactTree) leaves out of the lossless tree.
///
/// Every option only removes nodes; none rewrites one, so the result is
/// always a projection of the tree it came from. A removed node's children
/// are kept and attach to the nearest kept ancestor.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CompactOptions {
    /// Keep whitespace tokens. Off by default: the source and the spans of
    /// the remaining nodes recover them.
    pub keep_whitespace: bool,
    /// Keep comment tokens. On by default, since a reader often wants them.
    pub keep_comments: bool,
    /// Keep nodes the grammar marks anonymous (`syntax_named` false):
    /// punctuation, operators and keywords. Off by default, because their
    /// text is in the source at the gaps between named nodes.
    pub keep_anonymous: bool,
    /// Grammar kinds (`syntax_kind`) whose subtree collapses to a single
    /// node with no children, keeping its span. [`outline`](Self::outline)
    /// collapses statement blocks, which leaves declarations, signatures,
    /// and the span of each body.
    pub collapse_kinds: Vec<String>,
}

impl CompactOptions {
    /// Keep every node: the projection that only re-encodes the tree.
    pub fn everything() -> Self {
        Self {
            keep_whitespace: true,
            keep_comments: true,
            keep_anonymous: true,
            collapse_kinds: Vec::new(),
        }
    }

    /// The default view with statement blocks collapsed, so declarations,
    /// signatures and the spans of their bodies remain. The kinds are the
    /// block of each tree-sitter grammar the bridge ships: `compound_statement`
    /// (C, C++), `block` (Rust) and `statement_block` (JavaScript,
    /// TypeScript). Namespace, module and class bodies are not blocks, so
    /// their members stay.
    pub fn outline() -> Self {
        Self {
            collapse_kinds: ["compound_statement", "block", "statement_block"]
                .map(String::from)
                .to_vec(),
            ..Self::default()
        }
    }
}

impl Default for CompactOptions {
    fn default() -> Self {
        Self {
            keep_whitespace: false,
            keep_comments: true,
            keep_anonymous: false,
            collapse_kinds: Vec::new(),
        }
    }
}
