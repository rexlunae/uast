use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::compact_tree_wire::CompactTreeWire;
use super::{
    AttributeValue, CompactError, CompactKind, CompactNode, CompactOptions, NodeId, NodeType, Span,
    Tree,
};

/// A smaller, read-only, lossy view of a [`Tree`] for consumers that only
/// read structure, such as a language model given a file to translate.
///
/// The lossless tree stores every whitespace run as a node and repeats every
/// attribute name on every node, so its JSON runs to about a hundred times the
/// size of the source. The compact view instead:
///
/// - leaves out trivia and anonymous grammar tokens (see [`CompactOptions`]),
///   whose text the source and the remaining spans still recover;
/// - writes each distinct node type and attribute set once, in
///   [`kinds`](Self::kinds), and has nodes refer to it by index;
/// - drops what can be derived (subtree sizes, child identifiers) and writes
///   each node as a short array, its position relative to the previous one.
///
/// It is a projection: every compact node is a node of the tree, in the same
/// order, with the same span, type, attributes and `syntax_field`, and a
/// compact node's parent is one of its ancestors in the tree.
/// [`check_projection`](Self::check_projection) verifies that against a tree.
/// The format is versioned by [`VERSION`](Self::VERSION); a reader refuses a
/// version it does not know rather than misreading it.
///
/// # JSON
///
/// ```text
/// {"v": 1,
///  "kinds":  [{"type": "Group", "attributes": {"syntax_kind": "call_expression"}}, ...],
///  "fields": ["function", "arguments", ...],
///  "shapes": [[kind], [kind, field], ...],
///  "root":   [shape, gap, length, [child, child, ...]]}
/// ```
///
/// A node is `[shape, gap, length]`, followed by an array of its children
/// when it has any; `gap` is left out when it is zero. A shape pairs a kind
/// with the field the node fills, and shapes are numbered most frequent
/// first, so the common ones cost a single digit. `gap` counts bytes from the
/// end of the previous sibling, or from the parent's start for a first
/// child, to the node's start; it is negative only for a synthesized node
/// (whose span is empty at offset 0) placed after real ones. Each level of
/// the tree is two levels of JSON, so a reader with a recursion limit (serde_json's is 128)
/// reads views about half that deep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "CompactTreeWire", into = "CompactTreeWire")]
pub struct CompactTree {
    pub(crate) kinds: Vec<CompactKind>,
    pub(crate) fields: Vec<String>,
    pub(crate) nodes: Vec<CompactNode>,
}

/// The attribute a node's field name is held in, per node, outside its kind.
const FIELD: &str = "syntax_field";

impl CompactTree {
    /// The format version this crate writes and reads.
    pub const VERSION: u32 = 1;

    /// Projects `tree` under `options`. `source` is the text the tree was
    /// parsed from, when there is one: with it, an attribute whose value is
    /// exactly the node's source text is not stored (see
    /// [`CompactKind::source_text`]). Without it every attribute is stored.
    ///
    /// The root is always kept. A node outside `source` keeps its attributes.
    pub fn from_tree(tree: &Tree, source: Option<&str>, options: &CompactOptions) -> Self {
        let mut kinds: Vec<CompactKind> = Vec::new();
        let mut kind_index: HashMap<CompactKind, u32> = HashMap::new();
        let mut fields: Vec<String> = Vec::new();
        let mut field_index: HashMap<String, u32> = HashMap::new();
        let mut nodes: Vec<CompactNode> = Vec::new();
        // (tree node, index of the nearest kept ancestor in `nodes`)
        let mut stack: Vec<(NodeId, Option<usize>)> = vec![(tree.root(), None)];
        // A well-formed tree visits each node once; a deserialized arena
        // that shares or cycles children must still terminate.
        let mut budget = tree.pre_order_ids().len();
        while let Some((id, parent)) = stack.pop() {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let Some(node) = tree.try_node(id) else {
                continue;
            };
            let is_root = id == tree.root();
            let field = node.attribute(FIELD).and_then(AttributeValue::as_text);
            let collapse = node
                .attribute("syntax_kind")
                .and_then(AttributeValue::as_text)
                .is_some_and(|k| options.collapse_kinds.iter().any(|c| c == k));
            let attach = if is_root || keeps(node, options) {
                let kind = compact_kind(node, source);
                let kind = *kind_index.entry(kind.clone()).or_insert_with(|| {
                    kinds.push(kind);
                    (kinds.len() - 1) as u32
                });
                let field = field.map(|f| {
                    *field_index.entry(f.to_string()).or_insert_with(|| {
                        fields.push(f.to_string());
                        (fields.len() - 1) as u32
                    })
                });
                if let Some(p) = parent {
                    nodes[p].children += 1;
                }
                nodes.push(CompactNode {
                    kind,
                    span: node.span,
                    field,
                    children: 0,
                });
                Some(nodes.len() - 1)
            } else {
                parent
            };
            if collapse && attach != parent {
                continue;
            }
            for &child in node.children.iter().rev() {
                stack.push((child, attach));
            }
        }
        Self {
            kinds,
            fields,
            nodes,
        }
    }

    /// The kind table.
    pub fn kinds(&self) -> &[CompactKind] {
        &self.kinds
    }

    /// The field-name table.
    pub fn fields(&self) -> &[String] {
        &self.fields
    }

    /// The nodes in pre-order; the first is the root.
    pub fn nodes(&self) -> &[CompactNode] {
        &self.nodes
    }

    /// The kind of `node`, when its index is in the table.
    pub fn kind(&self, node: &CompactNode) -> Option<&CompactKind> {
        self.kinds.get(node.kind as usize)
    }

    /// The node type of `node`.
    pub fn node_type(&self, node: &CompactNode) -> Option<NodeType> {
        self.kind(node).map(|k| k.node_type)
    }

    /// The grammar's `syntax_kind` for `node`, when it has one.
    pub fn syntax_kind(&self, node: &CompactNode) -> Option<&str> {
        self.kind(node).and_then(CompactKind::syntax_kind)
    }

    /// The grammar field `node` fills in its parent (`syntax_field`).
    pub fn field(&self, node: &CompactNode) -> Option<&str> {
        node.field
            .and_then(|f| self.fields.get(f as usize))
            .map(String::as_str)
    }

    /// The attribute `key` of `node`, including one recovered from `source`
    /// when the kind lists it under [`CompactKind::source_text`], and the
    /// node's `syntax_field`.
    pub fn attribute(
        &self,
        node: &CompactNode,
        key: &str,
        source: Option<&str>,
    ) -> Option<AttributeValue> {
        if key == FIELD {
            return self
                .field(node)
                .map(|f| AttributeValue::Text(f.to_string()));
        }
        let kind = self.kind(node)?;
        if let Some(value) = kind.attribute(key) {
            return Some(value.clone());
        }
        if kind.source_text.iter().any(|k| k == key) {
            return slice(source?, node.span).map(|s| AttributeValue::Text(s.to_string()));
        }
        None
    }

    /// The direct children of the node at pre-order position `index`, as
    /// positions.
    pub fn children_of(&self, index: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let Some(node) = self.nodes.get(index) else {
            return out;
        };
        let mut next = index + 1;
        for _ in 0..node.children {
            if next >= self.nodes.len() {
                break;
            }
            out.push(next);
            next = self.skip(next);
        }
        out
    }

    /// For each node, the position just past its subtree, in one pass.
    pub(crate) fn subtree_ends(&self) -> Vec<usize> {
        let mut ends = vec![self.nodes.len(); self.nodes.len()];
        // (position, children still to see)
        let mut open: Vec<(usize, u32)> = Vec::new();
        for (i, node) in self.nodes.iter().enumerate() {
            while let Some(&(at, 0)) = open.last() {
                ends[at] = i;
                open.pop();
            }
            if let Some(top) = open.last_mut() {
                top.1 -= 1;
            }
            open.push((i, node.children));
        }
        ends
    }

    /// The position after the subtree at `index`, iteratively.
    fn skip(&self, index: usize) -> usize {
        let mut pending: u64 = 1;
        let mut at = index;
        while pending > 0 && at < self.nodes.len() {
            pending = pending - 1 + u64::from(self.nodes[at].children);
            at += 1;
        }
        at
    }

    /// Checks that this view is a projection of `tree`: each compact node,
    /// in pre-order, matches a later node of the tree's pre-order with the
    /// same type, span, field and attributes (those under `source_text`
    /// compared against `source`), lying under the match of its compact
    /// parent.
    pub fn check_projection(&self, tree: &Tree, source: Option<&str>) -> Result<(), CompactError> {
        let order = tree.pre_order_ids();
        // Each tree node's parent, to test ancestry without a quadratic scan.
        let mut parent_of: HashMap<NodeId, NodeId> = HashMap::new();
        for &id in &order {
            for &child in &tree.node(id).children {
                parent_of.insert(child, id);
            }
        }
        // Stack of (matched tree node, children still expected).
        let mut open: Vec<(NodeId, u32)> = Vec::new();
        let mut cursor = 0;
        for (i, node) in self.nodes.iter().enumerate() {
            while open.last().is_some_and(|&(_, left)| left == 0) {
                open.pop();
            }
            let ancestor = open.last().map(|&(id, _)| id);
            let found = loop {
                let Some(&candidate) = order.get(cursor) else {
                    return Err(CompactError::Unmatched { node: i });
                };
                cursor += 1;
                let under = ancestor.is_none_or(|a| is_ancestor(&parent_of, a, candidate));
                if under && self.matches(i, node, tree, candidate, source)? {
                    break candidate;
                }
            };
            if let Some(top) = open.last_mut() {
                top.1 -= 1;
            }
            open.push((found, node.children));
        }
        Ok(())
    }

    fn matches(
        &self,
        i: usize,
        node: &CompactNode,
        tree: &Tree,
        id: NodeId,
        source: Option<&str>,
    ) -> Result<bool, CompactError> {
        let original = tree.node(id);
        let kind = &self.kinds[node.kind as usize];
        if original.node_type != kind.node_type || original.span != node.span {
            return Ok(false);
        }
        let field = original.attribute(FIELD).and_then(AttributeValue::as_text);
        if field != self.field(node) {
            return Ok(false);
        }
        let mut expected: Vec<(String, AttributeValue)> = kind.attributes.clone();
        for key in &kind.source_text {
            let text = source
                .and_then(|s| slice(s, node.span))
                .ok_or(CompactError::MissingSource { node: i })?;
            expected.push((key.clone(), AttributeValue::Text(text.to_string())));
        }
        let mut actual: Vec<(String, AttributeValue)> = original
            .attributes
            .iter()
            .filter(|(k, v)| !is_field(k, v))
            .cloned()
            .collect();
        expected.sort_by(|a, b| a.0.cmp(&b.0));
        actual.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(expected == actual)
    }
}

/// Whether this attribute is the node's field, which the view holds per node.
/// A non-text `syntax_field` is not a field name, so it stays in the kind.
fn is_field(key: &str, value: &AttributeValue) -> bool {
    key == FIELD && value.as_text().is_some()
}

/// Whether `ancestor` is a proper ancestor of `id`.
fn is_ancestor(parent_of: &HashMap<NodeId, NodeId>, ancestor: NodeId, id: NodeId) -> bool {
    let mut at = id;
    while let Some(&up) = parent_of.get(&at) {
        if up == ancestor {
            return true;
        }
        at = up;
    }
    false
}

/// Whether the projection keeps `node` (the root is kept by the caller).
fn keeps(node: &super::Node, options: &CompactOptions) -> bool {
    if node.node_type == NodeType::TOKEN {
        match node.attribute("kind").and_then(AttributeValue::as_text) {
            Some("whitespace") if !options.keep_whitespace => return false,
            Some("comment") if !options.keep_comments => return false,
            _ => {}
        }
    }
    let anonymous = matches!(
        node.attribute("syntax_named"),
        Some(AttributeValue::Flag(false))
    );
    !(anonymous && !options.keep_anonymous)
}

/// The kind of `node`: its type and every attribute but its field, with the
/// attributes that repeat its own source text listed by key instead. Keys are
/// sorted, so equal attribute sets give one kind whatever order they came in.
fn compact_kind(node: &super::Node, source: Option<&str>) -> CompactKind {
    let text = source.and_then(|s| slice(s, node.span));
    let mut attributes = Vec::new();
    let mut source_text = Vec::new();
    for (key, value) in &node.attributes {
        if is_field(key, value) {
            continue;
        }
        match (value, text) {
            (AttributeValue::Text(v), Some(t)) if !node.span.is_empty() && v == t => {
                source_text.push(key.clone());
            }
            _ => attributes.push((key.clone(), value.clone())),
        }
    }
    attributes.sort_by(|a, b| a.0.cmp(&b.0));
    source_text.sort();
    CompactKind {
        node_type: node.node_type,
        attributes,
        source_text,
    }
}

/// The source text under `span`, when it is in range and on char boundaries.
fn slice(source: &str, span: Span) -> Option<&str> {
    let start = usize::try_from(span.start).ok()?;
    let end = usize::try_from(span.end).ok()?;
    source.get(start..end)
}
