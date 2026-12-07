use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::compact_tree_wire::CompactTreeWire;
use super::{
    AttributeKey, AttributeName, AttributeValue, CompactError, CompactFieldId, CompactKind,
    CompactKindId, CompactNode, CompactOptions, Node, NodeId, NodeType, Span, TokenKind, Tree,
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
///
/// A [`NodeRef`](AttributeValue::NodeRef) attribute in a view names a
/// position in [`nodes`](Self::nodes), not an arena id of the tree. When its
/// target was left out, it names the nearest kept node containing the target.
///
/// # JSON
///
/// The format is versioned by [`VERSION`](Self::VERSION); a reader refuses a
/// version it does not know rather than misreading it.
///
/// ```text
/// {"v": 1,
///  "attributes": ["language", "role", "syntax_kind", "syntax_named", "identifier"],
///  "kinds":  [["Root", "code:c++"],
///             ["Group", null, "call_expression", "call_expression", true],
///             ["Name", null, null, "identifier", true, {}], ...],
///  "fields": ["function", "arguments", ...],
///  "shapes": [[kind], [kind, field], ...],
///  "root":   [shape, gap, tail, [child, child, ...]]}
/// ```
///
/// A kind is a row: its node type (a core name, or `[dialect, type_id]`),
/// then its value in each `attributes` column, `null` where it has none,
/// with trailing `null`s left out. A value is bare JSON: a string, a boolean,
/// a number, `{"node": position}` for a reference, or `{}` for an attribute
/// whose value is the node's own source text.
///
/// A shape pairs a kind with the field the node fills; shapes are numbered
/// most frequent first, so the common ones cost one digit. A leaf is
/// `[shape, gap, length]` and a parent `[shape, gap, tail, [children]]`,
/// with `gap` left out when it is zero. `gap` counts bytes from the end of
/// the previous sibling, or from the parent's start for a first child, to
/// the node's start; it is negative only for a synthesized node (whose span
/// is empty at offset 0) placed after real ones. `tail` counts bytes from
/// the last child's end to the parent's end.
///
/// Each level of the tree is two levels of JSON, so a reader with a
/// recursion limit (serde_json's is 128) reads views about half that deep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "CompactTreeWire", into = "CompactTreeWire")]
pub struct CompactTree {
    pub(crate) kinds: Vec<CompactKind>,
    pub(crate) fields: Vec<String>,
    pub(crate) nodes: Vec<CompactNode>,
}

/// The attribute a node's field name is held in, per node, outside its kind.
const FIELD: AttributeKey = AttributeKey::SyntaxField;

impl CompactTree {
    /// The format version this crate writes and reads.
    pub const VERSION: u32 = 1;

    /// Projects `tree` under `options`. `source` is the text the tree was
    /// parsed from, when there is one: with it, an attribute other than
    /// `syntax_kind` whose value is exactly the node's source text is not
    /// stored (see [`CompactKind::source_text`]). Without it every attribute
    /// is stored.
    ///
    /// The root is always kept. A node outside `source` keeps its attributes.
    pub fn from_tree(tree: &Tree, source: Option<&str>, options: &CompactOptions) -> Self {
        let mut fields: Vec<String> = Vec::new();
        let mut field_index: HashMap<String, CompactFieldId> = HashMap::new();
        let mut nodes: Vec<CompactNode> = Vec::new();
        // The tree node behind each compact node, and the compact position
        // every visited tree node belongs to (itself, or its nearest kept
        // ancestor), for remapping references.
        let mut origin: Vec<NodeId> = Vec::new();
        let mut position_of: HashMap<NodeId, usize> = HashMap::new();
        // (tree node, nearest kept ancestor's position, inside a collapse)
        let mut stack: Vec<(NodeId, Option<usize>, bool)> = vec![(tree.root(), None, false)];
        // A well-formed tree visits each node once; a deserialized arena
        // that shares or cycles children must still terminate.
        let mut budget = tree.pre_order_ids().len();
        while let Some((id, parent, collapsed)) = stack.pop() {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let Some(node) = tree.try_node(id) else {
                continue;
            };
            let kept = !collapsed && (id == tree.root() || keeps(node, options));
            let attach = if kept {
                let field = node
                    .attribute(FIELD)
                    .and_then(AttributeValue::as_text)
                    .map(|f| {
                        *field_index.entry(f.to_string()).or_insert_with(|| {
                            fields.push(f.to_string());
                            CompactFieldId((fields.len() - 1) as u32)
                        })
                    });
                if let Some(p) = parent {
                    nodes[p].children += 1;
                }
                nodes.push(CompactNode {
                    kind: CompactKindId(0),
                    field,
                    span: node.span,
                    children: 0,
                });
                origin.push(id);
                Some(nodes.len() - 1)
            } else {
                parent
            };
            if let Some(at) = attach {
                position_of.entry(id).or_insert(at);
            }
            let collapse = collapsed
                || (kept
                    && node
                        .attribute(AttributeKey::SyntaxKind)
                        .and_then(AttributeValue::as_text)
                        .is_some_and(|k| options.collapse_kinds.iter().any(|c| c == k)));
            for &child in node.children.iter().rev() {
                stack.push((child, attach, collapse));
            }
        }
        let mut kinds: Vec<CompactKind> = Vec::new();
        let mut kind_index: HashMap<CompactKind, CompactKindId> = HashMap::new();
        for (node, &id) in nodes.iter_mut().zip(&origin) {
            let kind = compact_kind(tree.node(id), source, &position_of);
            node.kind = *kind_index.entry(kind.clone()).or_insert_with(|| {
                kinds.push(kind);
                CompactKindId((kinds.len() - 1) as u32)
            });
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
        self.kinds.get(node.kind.index())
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
            .and_then(|f| self.fields.get(f.index()))
            .map(String::as_str)
    }

    /// The attribute `key` of `node`, including one recovered from `source`
    /// when the kind lists it under [`CompactKind::source_text`], and the
    /// node's `syntax_field`.
    pub fn attribute(
        &self,
        node: &CompactNode,
        key: impl AttributeName,
        source: Option<&str>,
    ) -> Option<AttributeValue> {
        let key = key.attribute_name();
        if key == FIELD
            && let Some(field) = self.field(node)
        {
            return Some(AttributeValue::Text(field.to_string()));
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

    /// Every node reference names a position in the view.
    pub(crate) fn check_references(&self) -> Result<(), String> {
        for kind in &self.kinds {
            for (key, value) in &kind.attributes {
                if let AttributeValue::NodeRef(target) = value
                    && target.as_usize() >= self.nodes.len()
                {
                    return Err(format!(
                        "attribute {key:?} names node {}, past the last",
                        target.as_usize()
                    ));
                }
            }
        }
        Ok(())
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
    /// parent. A reference must name the match of its target, or when the
    /// target was left out, the match of its nearest ancestor that was kept.
    pub fn check_projection(&self, tree: &Tree, source: Option<&str>) -> Result<(), CompactError> {
        let order = tree.pre_order_ids();
        // Each tree node's parent, to test ancestry without a quadratic scan.
        let mut parent_of: HashMap<NodeId, NodeId> = HashMap::new();
        for &id in &order {
            for &child in &tree.node(id).children {
                parent_of.insert(child, id);
            }
        }
        let mut matched: Vec<NodeId> = Vec::with_capacity(self.nodes.len());
        // References are checked once every node has its match.
        let mut references: Vec<(usize, NodeId, NodeId)> = Vec::new();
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
                if !under {
                    continue;
                }
                if let Some(refs) = self.matches(i, node, tree.node(candidate), source)? {
                    references.extend(refs.into_iter().map(|(at, to)| (i, at, to)));
                    break candidate;
                }
            };
            if let Some(top) = open.last_mut() {
                top.1 -= 1;
            }
            open.push((found, node.children));
            matched.push(found);
        }
        // A reference names its target's match, or the match of the target's nearest
        // ancestor that has one.
        let position_of: HashMap<NodeId, usize> = matched
            .iter()
            .enumerate()
            .map(|(at, &id)| (id, at))
            .collect();
        for (i, position, target) in references {
            let mut at = Some(target);
            let mut expected = None;
            while let Some(id) = at {
                if let Some(&p) = position_of.get(&id) {
                    expected = Some(p);
                    break;
                }
                at = parent_of.get(&id).copied();
            }
            if expected != Some(position.as_usize()) {
                return Err(CompactError::Unmatched { node: i });
            }
        }
        Ok(())
    }

    /// Whether the compact node at `i` matches `original`, and if so the
    /// references it makes, as (compact position, original target).
    fn matches(
        &self,
        i: usize,
        node: &CompactNode,
        original: &Node,
        source: Option<&str>,
    ) -> Result<Option<Vec<(NodeId, NodeId)>>, CompactError> {
        let kind = &self.kinds[node.kind.index()];
        if original.node_type != kind.node_type || original.span != node.span {
            return Ok(None);
        }
        let field = original.attribute(FIELD).and_then(AttributeValue::as_text);
        if field != self.field(node) {
            return Ok(None);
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
        if expected.len() != actual.len() {
            return Ok(None);
        }
        expected.sort_by(|a, b| a.0.cmp(&b.0));
        actual.sort_by(|a, b| a.0.cmp(&b.0));
        let mut references = Vec::new();
        for ((ek, ev), (ak, av)) in expected.iter().zip(&actual) {
            if ek != ak {
                return Ok(None);
            }
            match (ev, av) {
                (AttributeValue::NodeRef(at), AttributeValue::NodeRef(to)) => {
                    references.push((*at, *to));
                }
                _ if ev == av => {}
                _ => return Ok(None),
            }
        }
        Ok(Some(references))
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
fn keeps(node: &Node, options: &CompactOptions) -> bool {
    match node.token_kind() {
        Some(TokenKind::Whitespace) if !options.keep_whitespace => return false,
        Some(TokenKind::Comment) if !options.keep_comments => return false,
        _ => {}
    }
    let anonymous = matches!(
        node.attribute(AttributeKey::SyntaxNamed),
        Some(AttributeValue::Flag(false))
    );
    !(anonymous && !options.keep_anonymous)
}

/// The kind of `node`: its type and every attribute but its field, with the
/// attributes that repeat its own source text listed by key instead, and
/// references renumbered to compact positions. `syntax_kind` is always
/// stored, so a grammar kind is found without the source. Keys are sorted,
/// so equal attribute sets give one kind whatever order they came in.
fn compact_kind(
    node: &Node,
    source: Option<&str>,
    position_of: &HashMap<NodeId, usize>,
) -> CompactKind {
    let text = source.and_then(|s| slice(s, node.span));
    let mut attributes = Vec::new();
    let mut source_text = Vec::new();
    for (key, value) in &node.attributes {
        if is_field(key, value) {
            continue;
        }
        match (value, text) {
            (AttributeValue::Text(v), Some(t))
                if *key != AttributeKey::SyntaxKind && !node.span.is_empty() && v == t =>
            {
                source_text.push(key.clone());
            }
            (AttributeValue::NodeRef(target), _) => {
                // A target outside the walk is unreachable from the root;
                // the root contains everything, so it stands in.
                let at = position_of.get(target).copied().unwrap_or(0);
                attributes.push((key.clone(), AttributeValue::NodeRef(NodeId::new(at as u32))));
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
