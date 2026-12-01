use serde::{Deserialize, Serialize};

use super::{Arity, AttributeValue, MachineNode, MathRule, Node, NodeId, NodeType, TreeError};
use crate::{ByteOrder, DialectId, LanguageBearing, LanguageTag, MathNode, SourceLanguage};

/// An arena-allocated tree spine (spec 0001).
///
/// Node identifiers index a node arena; the root is a single `Root`
/// node with exactly one body child (PR-1). Revisions — [fill_hole](Self::fill_hole),
/// [close_hole](Self::close_hole), [replace_subtree](Self::replace_subtree) —
/// return new trees and leave the receiver untouched, so identifiers held
/// into unrevised regions keep resolving to the pre-revision subtrees
/// (spec 0001 INV-6).
///
/// Revisions clone the arena (and `compact` it to the reachable set);
/// path-only copy-on-write that clones just the revised branch is a
/// recorded performance follow-up (0001 §4.1), not yet implemented.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tree {
    nodes: Vec<Node>,
    root: NodeId,
}

impl Tree {
    /// Builds a tree from nodes and a root. Internal: the builder owns
    /// arena assembly; well-formedness is established by [`check`](Self::check).
    pub(crate) fn from_parts(nodes: Vec<Node>, root: NodeId) -> Self {
        Self { nodes, root }
    }

    /// The identifier of the tree's root node.
    pub fn root(&self) -> NodeId {
        self.root
    }

    /// The root's body (PR-1): its only child, or else its single
    /// structural (non-`Token`) child, with any other children being tokens
    /// outside the body's span (spec 0001 §5.4). A lone child is the body
    /// whatever its type, so a `Token` can still be a whole body. `None`
    /// when the root is not a `Root` or no single body exists. Total on
    /// malformed arenas: an out-of-range child counts as structural, and
    /// `check` reports it.
    pub fn body(&self) -> Option<NodeId> {
        let root = self.try_node(self.root)?;
        if root.node_type != NodeType::ROOT {
            return None;
        }
        if let &[only] = root.children.as_slice() {
            return Some(only);
        }
        let mut body = None;
        for &child in &root.children {
            let is_token = self
                .try_node(child)
                .is_some_and(|n| n.node_type == NodeType::TOKEN);
            if is_token {
                continue;
            }
            if body.is_some() {
                return None;
            }
            body = Some(child);
        }
        body
    }

    /// The node at `id`. The identifier must have been issued by this
    /// tree; [`try_node`](Self::try_node) is the fallible form.
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.as_usize()]
    }

    /// The node at `id`, when the identifier is in bounds.
    pub fn try_node(&self, id: NodeId) -> Option<&Node> {
        if id.as_usize() < self.nodes.len() {
            Some(&self.nodes[id.as_usize()])
        } else {
            None
        }
    }

    /// The subtree extent of the node at `id`.
    pub fn subtree_size(&self, id: NodeId) -> u32 {
        self.node(id).subtree_size
    }

    /// The parent of `id`, when it has one (the root has none).
    pub fn parent_of(&self, id: NodeId) -> Option<NodeId> {
        for (i, node) in self.nodes.iter().enumerate() {
            if node.children.contains(&id) {
                return Some(NodeId::new(i as u32));
            }
        }
        None
    }

    /// All node identifiers of the tree in pre-order (spec 0001 §4.1).
    pub fn pre_order_ids(&self) -> Vec<NodeId> {
        self.subtree_ids(self.root)
    }

    /// The identifiers of the subtree at `from`, in pre-order, bounded
    /// by its subtree extent.
    pub fn subtree_ids(&self, from: NodeId) -> Vec<NodeId> {
        let budget = self.node(from).subtree_size;
        let mut stack: Vec<NodeId> = vec![from];
        let mut out: Vec<NodeId> = Vec::new();
        while !stack.is_empty() && (out.len() as u32) < budget {
            let id = stack.pop().expect("stack non-empty");
            let children = self.node(id).children.clone();
            let mut i = children.len();
            while i > 0 {
                i -= 1;
                stack.push(children[i]);
            }
            out.push(id);
        }
        out
    }

    /// The identifiers of all `Hole` nodes reachable from the root.
    pub fn holes(&self) -> Vec<NodeId> {
        let mut result: Vec<NodeId> = Vec::new();
        for id in self.pre_order_ids() {
            if self.node(id).node_type == NodeType::HOLE {
                result.push(id);
            }
        }
        result
    }

    /// Whether the tree holds no `Hole` nodes — a finished tree
    /// (spec 0001 PR-2).
    pub fn is_finished(&self) -> bool {
        self.holes().is_empty()
    }

    /// Runs the full well-formedness check of spec 0001 §6: single `Root`
    /// body (PR-1), reachability of every arena entry (a tree is one rooted
    /// structure), no shared/cycled reachable identifiers, subtree-size
    /// consistency, span containment (INV-4), barrier placement (PR-4),
    /// `Error` non-nesting (PR-3), embedded-language bodies (PR-6), and the
    /// node type's production rule (§5.2). It is total: on malformed input it
    /// returns an error rather than panicking.
    pub fn check(&self) -> Result<(), TreeError> {
        if self.try_node(self.root).is_none() {
            return Err(TreeError::UnknownNode { id: self.root });
        }
        let Some(body) = self.body() else {
            return Err(TreeError::InvalidRoot { id: self.root });
        };
        self.check_root_body(body)?;
        let mut visited: Vec<bool> = vec![false; self.nodes.len()];
        let root_language =
            self.node(self.root)
                .source_language()
                .map_err(|error| TreeError::InvalidLanguage {
                    id: self.root,
                    error,
                })?;
        self.walk(self.root, None, false, root_language.as_ref(), &mut visited)?;
        // Every arena entry must be reachable exactly once (spec 0001 §4.1).
        for (i, reached) in visited.iter().enumerate() {
            if !reached {
                return Err(TreeError::Unreachable {
                    id: NodeId::new(i as u32),
                });
            }
        }
        // Node references live in attributes, so the child walk never sees them.
        // A reference the arena does not hold would index out of bounds in a
        // later revision, so it is rejected here (spec 0001 §5.3).
        // A byte order is checked where it is written, not only when a path through
        // it is read, so a malformed one never passes as well formed (spec 0001 §4.4).
        for (index, node) in self.nodes.iter().enumerate() {
            if let Some(value) = node.attribute(Self::BYTE_ORDER)
                && value.as_text().and_then(ByteOrder::from_name).is_none()
            {
                return Err(TreeError::InvalidByteOrder {
                    id: NodeId::new(index as u32),
                });
            }
            for (_, value) in &node.attributes {
                let AttributeValue::NodeRef(target) = value else {
                    continue;
                };
                if target.as_usize() >= self.nodes.len() {
                    return Err(TreeError::UnknownNode { id: *target });
                }
            }
        }
        Ok(())
    }

    fn walk(
        &self,
        id: NodeId,
        parent: Option<NodeId>,
        under_error: bool,
        inherited: Option<&SourceLanguage>,
        visited: &mut Vec<bool>,
    ) -> Result<(), TreeError> {
        // Deep trees grow the stack instead of overflowing it.
        stacker::maybe_grow(64 * 1024, 1024 * 1024, || {
            self.walk_node(id, parent, under_error, inherited, visited)
        })
    }

    fn walk_node(
        &self,
        id: NodeId,
        parent: Option<NodeId>,
        under_error: bool,
        inherited: Option<&SourceLanguage>,
        visited: &mut Vec<bool>,
    ) -> Result<(), TreeError> {
        let node = self.try_node(id).ok_or(TreeError::UnknownNode { id })?;
        if visited[id.as_usize()] {
            return Err(TreeError::SharedChild { id });
        }
        visited[id.as_usize()] = true;
        if node.node_type == NodeType::ERROR && under_error {
            let p = parent.unwrap_or(id);
            return Err(TreeError::NestedError {
                parent: p,
                child: id,
            });
        }
        let child_under_error = under_error || node.node_type == NodeType::ERROR;
        if node.node_type == NodeType::BARRIER {
            let in_stream = parent
                .map(|p| self.node(p).node_type == NodeType::STREAM)
                .unwrap_or(false);
            if !in_stream {
                return Err(TreeError::BarrierOutsideStream { id });
            }
        }
        if let Some(p) = parent {
            let parent_span = self.node(p).span;
            if !parent_span.is_empty()
                && !node.span.is_empty()
                && !parent_span.contains_span(node.span)
            {
                return Err(TreeError::SpanViolation {
                    parent: p,
                    child: id,
                });
            }
        }
        // Bounds-check every child before touching it so malformed arenas
        // yield UnknownNode rather than an index panic.
        for &child in &node.children {
            if self.try_node(child).is_none() {
                return Err(TreeError::UnknownNode { id: child });
            }
        }
        let mut computed = 1u32;
        for &child in &node.children {
            computed = computed
                .checked_add(self.node(child).subtree_size)
                .ok_or(TreeError::TreeTooLarge { id })?;
        }
        if node.subtree_size != computed {
            return Err(TreeError::SizeMismatch {
                id,
                recorded: node.subtree_size,
                computed,
            });
        }
        self.check_production(id)?;
        let declared = node
            .source_language()
            .map_err(|error| TreeError::InvalidLanguage { id, error })?;
        if let Some(language) = &declared {
            self.check_embedding(id, language, inherited)?;
        }
        let governing = declared.as_ref().or(inherited);
        for &child in &node.children {
            self.walk(child, Some(id), child_under_error, governing, visited)?;
        }
        Ok(())
    }

    /// A `language` below the root that differs from the one it inherits opens
    /// an embedded language (spec 0001 §4.3, PR-6). The node carrying it is the
    /// embedded body, so a grammar whose root shape PR-1 fixes requires that
    /// shape here too. A human language can switch at any granularity, a word
    /// as well as a paragraph, so it fixes no shape below the root; a `Stream`
    /// names the language of its segments, not of itself (§5.2).
    fn check_embedding(
        &self,
        id: NodeId,
        language: &SourceLanguage,
        inherited: Option<&SourceLanguage>,
    ) -> Result<(), TreeError> {
        let node = self.node(id);
        if id == self.root || node.node_type == NodeType::STREAM || inherited == Some(language) {
            return Ok(());
        }
        let SourceLanguage::Grammar(_) = language else {
            return Ok(());
        };
        if let Some(expected) = expected_body(language, node.node_type) {
            return Err(TreeError::BadEmbeddedBody {
                id,
                expected: expected.into(),
                found: node.node_type.name().unwrap_or("<dialect>").into(),
            });
        }
        Ok(())
    }

    /// The effective language of the node at `id`: its own `language`
    /// attribute, or else the nearest ancestor's, and `und` when no node on
    /// the path declares one (spec 0001 §4.3).
    pub fn language_of(&self, id: NodeId) -> Result<SourceLanguage, TreeError> {
        let mut cursor = Some(id);
        while let Some(current) = cursor {
            // Devin review: indexing panicked on an id from another tree or an
            // earlier revision; an unknown id is an error like anywhere else.
            let node = self
                .try_node(current)
                .ok_or(TreeError::UnknownNode { id: current })?;
            let declared = node
                .source_language()
                .map_err(|error| TreeError::InvalidLanguage { id: current, error })?;
            if let Some(language) = declared {
                return Ok(language);
            }
            cursor = self.parent_of(current);
        }
        Ok(SourceLanguage::Natural(LanguageTag::undetermined()))
    }

    /// The attribute key that states a byte order (spec 0001 §4.4).
    pub const BYTE_ORDER: &'static str = "byte_order";

    /// The effective byte order of the node at `id`: its own `byte_order` attribute, or
    /// else the nearest ancestor's, and `None` when no node on the path states one —
    /// because the format fixes the order, or because the content has none (spec 0001
    /// §4.4).
    pub fn byte_order_of(&self, id: NodeId) -> Result<Option<ByteOrder>, TreeError> {
        let mut cursor = Some(id);
        while let Some(current) = cursor {
            let node = self
                .try_node(current)
                .ok_or(TreeError::UnknownNode { id: current })?;
            if let Some(value) = node.attribute(Self::BYTE_ORDER) {
                return value
                    .as_text()
                    .and_then(ByteOrder::from_name)
                    .map(Some)
                    .ok_or(TreeError::InvalidByteOrder { id: current });
            }
            cursor = self.parent_of(current);
        }
        Ok(None)
    }

    /// The root's body type must match the `language` attribute when a
    /// known language is declared (spec 0001 §6, PR-1).
    fn check_root_body(&self, body_id: NodeId) -> Result<(), TreeError> {
        let root = self.node(self.root);
        let body = self
            .try_node(body_id)
            .ok_or(TreeError::UnknownNode { id: body_id })?;
        let Some(language) =
            root.source_language()
                .map_err(|error| TreeError::InvalidLanguage {
                    id: self.root,
                    error,
                })?
        else {
            return Ok(());
        };
        let expected = expected_body(&language, body.node_type);
        if let Some(expected) = expected {
            return Err(TreeError::BadRootBody {
                id: self.root,
                expected: expected.into(),
                found: body.node_type.name().unwrap_or("<dialect>").into(),
            });
        }
        Ok(())
    }

    /// The production rule's requirement for the node at `id` (spec 0001
    /// §5.2), independent of the children it actually has.
    ///
    /// This is the symbolic half of constrained generation: a caller that
    /// builds a tree action by action asks what a node may still accept
    /// before it closes, rather than being told after the fact that the
    /// closed node broke a rule. The rule is read from the node's own type
    /// and attributes, so it is known the moment the node opens.
    ///
    /// `None` means the node type has no arity rule, or its rule is read
    /// from an attribute the node does not have yet. A node whose attributes
    /// name a rule it cannot have (a script with a limit's `position`) is an
    /// error, not `None`: [`check`](Self::check) rejects it.
    pub fn production(&self, id: NodeId) -> Result<Option<Arity>, TreeError> {
        let node = self.try_node(id).ok_or(TreeError::UnknownNode { id })?;
        // PR-1: one structural body, which `body` resolves to a lone child
        // whatever its type. Tokens beside it are not counted (§5.4).
        if node.node_type == NodeType::ROOT {
            return Ok(Some(Arity::exactly(1)));
        }
        if is_leaf_node_type(node.node_type) {
            return Ok(Some(Arity::exactly(0)));
        }
        // A math node whose attributes name another kind's rule can satisfy
        // no count, which is an error rather than an unknown rule.
        if let Some(kind) = MathNode::from_type(node.node_type)
            && Arity::classify_math(kind, node) == MathRule::Invalid
        {
            let found = node
                .attribute("position")
                .and_then(AttributeValue::as_text)
                .unwrap_or_default()
                .to_owned();
            return Err(TreeError::InvalidProductionAttribute {
                id,
                node: kind.name().to_string(),
                attribute: "position".to_string(),
                found,
            });
        }
        Ok(Arity::of(node))
    }

    /// Validates the node's production rule from spec 0001 §5.2: leaf
    /// types stay leaves and fixed-arity families get their required
    /// counts/order. Dialect-specific and remaining per-dialect grammar is
    /// a documented follow-up.
    ///
    /// Only what [`production`](Self::production) cannot express is checked
    /// here — child *types* (`Member` keys, `Object` members, a trailing
    /// `Block`) — so a node that `production` admits never fails for its
    /// count.
    fn check_production(&self, id: NodeId) -> Result<(), TreeError> {
        let node = self.node(id);
        let node_name = node.node_type.name().unwrap_or("<dialect>").to_string();
        // Child constraints count and type only structural children: `Token`
        // children are trivia (whitespace, comments) or syntax (punctuation,
        // keywords), which any interior node may interleave (spec 0001 §5.4).
        let children: Vec<NodeId> = node
            .children
            .iter()
            .copied()
            .filter(|&c| self.node(c).node_type != NodeType::TOKEN)
            .collect();
        let count = children.len() as u32;
        // A math symbol's spelling is its span, not tokens below it, so a
        // math leaf is as childless as a core one.
        let is_leaf = is_leaf_node_type(node.node_type)
            || MathNode::from_type(node.node_type).is_some_and(MathNode::is_leaf);
        if is_leaf && !node.children.is_empty() {
            return Err(TreeError::UnexpectedArity {
                id,
                node: node_name,
                expected: "a leaf".to_string(),
                found: node.children.len() as u32,
            });
        }
        if let Some(arity) = self.production(id)? {
            // PR-1 admits one structural body with tokens beside it (§5.4),
            // and a lone `Token` as a body in its own right. Every other rule
            // counts structural children.
            let counted = if node.node_type == NodeType::ROOT
                && node.children.len() == 1
                && self.node(node.children[0]).node_type == NodeType::TOKEN
            {
                1
            } else {
                count
            };
            if !arity.admits(counted) {
                return Err(TreeError::UnexpectedArity {
                    id,
                    node: node_name,
                    expected: arity.describe(),
                    found: counted,
                });
            }
        } else if let Some(kind) = MathNode::from_type(node.node_type) {
            // A script or limit without a usable `position` has no rule to
            // satisfy. `production` returns `None` for it, but that is not
            // permission: the count cannot be checked, so the node is
            // rejected rather than passed unexamined.
            if matches!(kind, MathNode::Script | MathNode::UnderOver) {
                return Err(TreeError::UnexpectedArity {
                    id,
                    node: kind.name().to_string(),
                    expected: match kind {
                        MathNode::Script => "a `position` naming its scripts",
                        _ => "a `position` naming its limits",
                    }
                    .to_string(),
                    found: count,
                });
            }
        }
        if node.node_type == NodeType::MEMBER
            && self.node(children[0]).node_type != NodeType::STRING
        {
            return Err(TreeError::MemberKeyNotString { id });
        }
        if node.node_type == NodeType::FUNCTION_DEF || node.node_type == NodeType::CLASS_DEF {
            if self.node(children[count as usize - 1]).node_type != NodeType::BLOCK {
                return Err(TreeError::ExpectedTrailingBlock {
                    id,
                    node: node_name,
                });
            }
        } else if node.node_type == NodeType::OBJECT {
            for &child in &children {
                if self.node(child).node_type != NodeType::MEMBER {
                    return Err(TreeError::UnexpectedArity {
                        id,
                        node: node_name,
                        expected: "only Member children".to_string(),
                        found: count,
                    });
                }
            }
        } else if node.node_type == NodeType::LIST {
            for &child in &children {
                if self.node(child).node_type != NodeType::LIST_ITEM {
                    return Err(TreeError::UnexpectedArity {
                        id,
                        node: node_name,
                        expected: "only ListItem children".to_string(),
                        found: count,
                    });
                }
            }
        } else if let Some(kind) = MathNode::from_type(node.node_type) {
            // The counts are in `production`, stride included (a prescript's
            // base-and-pairs rule is an arity stride, not a separate check);
            // what remains here is the child *kinds*.
            if !kind.is_leaf() {
                self.check_math_children(id, kind, &children)?;
            }
        }
        Ok(())
    }

    /// The math dialect's child kinds: a `Fenced` is its two fences around a
    /// row, and the kinds that name one child kind accept only that kind.
    fn check_math_children(
        &self,
        id: NodeId,
        kind: MathNode,
        children: &[NodeId],
    ) -> Result<(), TreeError> {
        let found = children.len() as u32;
        let shaped = |child: NodeId, expected: MathNode| {
            let child_type = self.node(child).node_type;
            MathNode::from_type(child_type) == Some(expected)
                || child_type == NodeType::HOLE
                || child_type == NodeType::ERROR
        };
        let well_shaped = match kind {
            MathNode::Fenced => {
                shaped(children[0], MathNode::Operator)
                    && shaped(children[1], MathNode::Row)
                    && shaped(children[2], MathNode::Operator)
            }
            _ => kind
                .child_kind()
                .is_none_or(|expected| children.iter().all(|&child| shaped(child, expected))),
        };
        if !well_shaped {
            let expected = match kind {
                MathNode::Fenced => "Operator, Row, Operator".to_string(),
                _ => format!(
                    "only {} children",
                    kind.child_kind().map_or("", MathNode::name)
                ),
            };
            return Err(TreeError::UnexpectedArity {
                id,
                node: kind.name().to_string(),
                expected,
                found,
            });
        }
        Ok(())
    }

    /// Fills the `Hole` at `hole` with the body of `replacement`
    /// (a `Root`-wrapped tree), honoring the hole's `expect`
    /// attribute (spec 0001 §9). Returns a new tree; the receiver is
    /// unchanged.
    pub fn fill_hole(&self, hole: NodeId, replacement: &Tree) -> Result<Tree, TreeError> {
        let node = self
            .try_node(hole)
            .ok_or(TreeError::UnknownNode { id: hole })?;
        if node.node_type != NodeType::HOLE {
            return Err(TreeError::NotAHole { id: hole });
        }
        if let Some(AttributeValue::Text(expected)) = node.attribute("expect") {
            let body_index = Self::replace_body_index(replacement)?;
            let found: Option<String> = replacement
                .node(body_index)
                .node_type
                .name()
                .map(|s| s.to_string());
            if expected != "*" && found != Some(expected.clone()) {
                return Err(TreeError::TypeMismatch {
                    expected: expected.clone(),
                    found: found.unwrap_or("<dialect>".to_string()),
                });
            }
        }
        replacement.check()?;
        self.splice(hole, Some(replacement))
    }

    /// Closes the `Hole` at `hole`, removing it from its parent's
    /// children and ending its repetition position (spec 0001 §9).
    pub fn close_hole(&self, hole: NodeId) -> Result<Tree, TreeError> {
        let node = self
            .try_node(hole)
            .ok_or(TreeError::UnknownNode { id: hole })?;
        if node.node_type != NodeType::HOLE {
            return Err(TreeError::NotAHole { id: hole });
        }
        self.splice(hole, None)
    }

    /// Replaces the subtree at `target` (other than the root) with the
    /// body of `replacement`. Returns a new tree.
    pub fn replace_subtree(&self, target: NodeId, replacement: &Tree) -> Result<Tree, TreeError> {
        if target == self.root {
            return Err(TreeError::CannotReplaceRoot { id: target });
        }
        if self.try_node(target).is_none() {
            return Err(TreeError::UnknownNode { id: target });
        }
        replacement.check()?;
        self.splice(target, Some(replacement))
    }

    /// The single body child index of a `Root`-wrapped replacement. Tokens
    /// under the replacement's root are not spliced in.
    fn replace_body_index(replacement: &Tree) -> Result<NodeId, TreeError> {
        replacement.body().ok_or(TreeError::InvalidRoot {
            id: replacement.root,
        })
    }

    /// Replaces the child at `target` within its parent with the body of
    /// `replacement` (or removes it when `None`), recomputes subtree extents
    /// along the ancestor path, compacts the arena to exactly the reachable
    /// nodes, and re-checks the result. Records nothing unreachable, so a
    /// revised tree passes `check` (orphans are rejected).
    fn splice(&self, target: NodeId, replacement: Option<&Tree>) -> Result<Tree, TreeError> {
        let parent = self
            .parent_of(target)
            .ok_or(TreeError::UnknownNode { id: target })?;
        let slot = self
            .node(parent)
            .children
            .iter()
            .position(|&c| c == target)
            .ok_or(TreeError::UnknownNode { id: target })?;

        let mut nodes = self.nodes.clone();
        match replacement {
            Some(rep) => {
                let body_index = Self::replace_body_index(rep)?;
                // Offset the appended ids past the whole current arena so
                // they cannot collide with surviving nodes; `compact` then
                // renumbers the reachable set contiguously.
                let offset = nodes.len() as u32;
                append_shifted(&mut nodes, rep, offset);
                let body = NodeId::new(body_index.index() + offset);
                nodes[parent.as_usize()].children[slot] = body;
                // Devin review: the replacement's root is not spliced in, so
                // the language it declared would be lost and its body would
                // inherit the host's. The body carries it instead, as an
                // embedded language (PR-6), unless the host already has it.
                let declared = rep.node(rep.root).source_language().map_err(|error| {
                    TreeError::InvalidLanguage {
                        id: rep.root,
                        error,
                    }
                })?;
                let body_declares = nodes[body.as_usize()]
                    .attributes
                    .iter()
                    .any(|(key, _)| key == "language");
                if let Some(language) = declared
                    && !body_declares
                    && self.language_of(parent)? != language
                {
                    // Attributes stay sorted by key, as `TreeBuilder` leaves
                    // them (Devin review).
                    let attributes = &mut nodes[body.as_usize()].attributes;
                    let at = attributes.partition_point(|(key, _)| key.as_str() < "language");
                    attributes.insert(
                        at,
                        (
                            "language".into(),
                            AttributeValue::Text(language.to_string()),
                        ),
                    );
                }
            }
            None => {
                nodes[parent.as_usize()].children.remove(slot);
            }
        }

        let mut cursor = Some(parent);
        while let Some(id) = cursor {
            recompute_size(&mut nodes, id)?;
            cursor = self.parent_of(id);
        }
        let tree = compact(nodes, self.root)?;
        tree.check()?;
        Ok(tree)
    }
}

/// Appends every node of `rep` to `nodes`, shifting child and node-reference
/// identifiers by `offset` (a uniform shift preserves `rep`-internal
/// references). Unreachable `rep` nodes are dropped later by `compact`.
fn append_shifted(nodes: &mut Vec<Node>, rep: &Tree, offset: u32) {
    for i in 0..rep.nodes.len() {
        let mut copy = rep.node(NodeId::new(i as u32)).clone();
        for k in 0..copy.children.len() {
            copy.children[k] = NodeId::new(copy.children[k].index() + offset);
        }
        copy.attributes = copy
            .attributes
            .iter()
            .map(|(key, value)| (key.clone(), shift_node_ref(value.clone(), offset)))
            .collect::<Vec<_>>();
        nodes.push(copy);
    }
}

/// Shifts a node-reference attribute by `offset`; other values pass
/// through unchanged.
fn shift_node_ref(value: AttributeValue, offset: u32) -> AttributeValue {
    match value {
        AttributeValue::NodeRef(r) => AttributeValue::NodeRef(NodeId::new(r.index() + offset)),
        other => other,
    }
}

/// Rebases a node-reference attribute through `new_id` by old index; `None`
/// means the referenced node is not reachable in the new arena (a dangling
/// reference, rejected by spec 0001 §5.3).
fn remap_node_ref(
    value: AttributeValue,
    new_id: &[Option<NodeId>],
) -> Result<AttributeValue, TreeError> {
    match value {
        AttributeValue::NodeRef(r) => {
            let mapped = new_id
                .get(r.as_usize())
                .copied()
                .flatten()
                .ok_or(TreeError::UnknownNode { id: r })?;
            Ok(AttributeValue::NodeRef(mapped))
        }
        other => Ok(other),
    }
}

/// Rewrites `nodes` into the smallest pre-order arena that reaches
/// everything from `root`, remapping identifiers contiguously. Drops
/// unreachable entries and rejects repeated reachable identifiers, so the
/// result always satisfies `check`'s reachability invariant.
fn compact(nodes: Vec<Node>, root: NodeId) -> Result<Tree, TreeError> {
    let count = nodes.len();
    if root.as_usize() >= count {
        return Err(TreeError::UnknownNode { id: root });
    }
    let mut new_id: Vec<Option<NodeId>> = Vec::new();
    let mut order: Vec<NodeId> = Vec::new();
    for _ in 0..count {
        new_id.push(None);
    }
    let mut stack: Vec<NodeId> = vec![root];
    while let Some(id) = stack.pop() {
        if id.as_usize() >= count {
            return Err(TreeError::UnknownNode { id });
        }
        if new_id[id.as_usize()].is_some() {
            return Err(TreeError::SharedChild { id });
        }
        new_id[id.as_usize()] = Some(NodeId::new(order.len() as u32));
        order.push(id);
        let node = &nodes[id.as_usize()];
        let mut i = node.children.len();
        while i > 0 {
            i -= 1;
            let child = node.children[i];
            if child.as_usize() >= count {
                return Err(TreeError::UnknownNode { id: child });
            }
            stack.push(child);
        }
    }
    let mut rebuilt: Vec<Node> = Vec::new();
    for &old in &order {
        let mut copy = nodes[old.as_usize()].clone();
        for k in 0..copy.children.len() {
            copy.children[k] =
                new_id[copy.children[k].as_usize()].expect("child is reachable and thus mapped");
        }
        copy.attributes = copy
            .attributes
            .iter()
            .map(|(key, value)| {
                let value = remap_node_ref(value.clone(), new_id.as_slice())?;
                Ok((key.clone(), value))
            })
            .collect::<Result<Vec<_>, TreeError>>()?;
        rebuilt.push(copy);
    }
    let new_root = new_id[root.as_usize()].expect("root is reachable");
    Ok(Tree::from_parts(rebuilt, new_root))
}

/// Whether `node_type` is a JSON data value (spec 0001 §5.2 Data seed).
fn is_data_value(node_type: NodeType) -> bool {
    node_type == NodeType::OBJECT
        || node_type == NodeType::ARRAY
        || node_type == NodeType::STRING
        || node_type == NodeType::NUMBER
        || node_type == NodeType::BOOLEAN
        || node_type == NodeType::NULL
}

/// Whether `node_type` is one of the leaf types of spec 0001 §5.2.
fn is_leaf_node_type(node_type: NodeType) -> bool {
    node_type == NodeType::TOKEN
        || node_type == NodeType::HOLE
        || node_type == NodeType::DISCOURSE_MARKER
        || node_type == NodeType::STRING
        || node_type == NodeType::NUMBER
        || node_type == NodeType::BOOLEAN
        || node_type == NodeType::NULL
        || node_type == NodeType::NAME
        || node_type == NodeType::LITERAL
        || node_type == NodeType::PARAMETER
        || node_type == NodeType::IMPORT
}

/// Recomputes the subtree extent of `id` from its children's extents.
fn recompute_size(nodes: &mut [Node], id: NodeId) -> Result<(), TreeError> {
    let mut size = 1u32;
    for &child in &nodes[id.as_usize()].children {
        size = size
            .checked_add(nodes[child.as_usize()].subtree_size)
            .ok_or(TreeError::TreeTooLarge { id })?;
    }
    nodes[id.as_usize()].subtree_size = size;
    Ok(())
}

/// The body type a language requires, as a description of what was expected,
/// when `found` is not one (spec 0001 §6, PR-1).
fn expected_body(language: &SourceLanguage, found: NodeType) -> Option<&'static str> {
    match language {
        SourceLanguage::Natural(tag) if !tag.is_undetermined() && found != NodeType::DISCOURSE => {
            Some("Discourse")
        }
        SourceLanguage::Natural(_) => None,
        // Only the dialects whose root shape spec 0001 fixes are checked. Every
        // other grammar — a typed dialect such as chat or gguf, or a listed
        // language reaching the spine through `Group` roles — fixes no root type.
        SourceLanguage::Grammar(grammar) => match grammar.dialect() {
            // JSON is exactly one data value, and the reader rejects anything
            // around it, so the root shape is fixed.
            Some(DialectId::JSON) if !is_data_value(found) => Some("a data value"),
            // YAML is a stream, not a single value: it holds comments,
            // directives and several documents (`---`), so its root is the
            // stream the grammar reads. A flow-only reader used to make one
            // value here, and this rule said so; a grammar that reads the
            // language cannot.
            Some(DialectId::YAML) if found != NodeType::MODULE => Some("Module"),
            Some(DialectId::PYTHON) if found != NodeType::MODULE => Some("Module"),
            Some(DialectId::MACHINE) if found != MachineNode::Program.node_type() => {
                Some("Program")
            }
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::AttributeValue;
    use super::NodeId;
    use super::{NodeType, Tree, TreeError};
    use crate::tree::{Span, TreeBuilder};

    fn token_node(builder: &mut TreeBuilder, kind: &str, span: Span) -> NodeId {
        builder
            .push_leaf(
                NodeType::TOKEN,
                span,
                vec![("kind".to_string(), AttributeValue::Text(kind.to_string()))],
            )
            .expect("token")
    }

    /// Builds `root -> sentence -> [word, hole(expect Token), period]`.
    fn sentence_with_hole() -> (Tree, NodeId) {
        let mut b = TreeBuilder::new();
        let word = token_node(&mut b, "word", Span::new(0, 5).expect("word span"));
        let hole = b
            .push_leaf(
                NodeType::HOLE,
                Span::EMPTY,
                vec![(
                    "expect".to_string(),
                    AttributeValue::Text("Token".to_string()),
                )],
            )
            .expect("hole");
        let period = token_node(&mut b, "symbol", Span::new(5, 6).expect("period span"));
        let sentence = b
            .push(
                NodeType::SENTENCE,
                Span::new(0, 6).expect("sentence span"),
                Vec::new(),
                &[word, hole, period],
            )
            .expect("sentence");
        let root = b
            .push(
                NodeType::ROOT,
                Span::new(0, 6).expect("root span"),
                Vec::new(),
                &[sentence],
            )
            .expect("root");
        (b.finish(root).expect("well-formed tree"), hole)
    }

    /// A `Root`-wrapped body of the given kind, for replacements.
    fn wrapped(node_type: NodeType, span: Span) -> Tree {
        let mut b = TreeBuilder::new();
        let body = b.push_leaf(node_type, span, Vec::new()).expect("body");
        let root = b
            .push(NodeType::ROOT, span, Vec::new(), &[body])
            .expect("root");
        b.finish(root).expect("wrapped tree")
    }

    #[test]
    fn pre_order_covers_every_node_exactly_once() {
        let (tree, _) = sentence_with_hole();
        let ids = tree.pre_order_ids();
        assert_eq!(ids.len(), 5);
        assert_eq!(tree.node(ids[0]).node_type, NodeType::ROOT);
        for i in 0..ids.len() {
            assert!(tree.try_node(ids[i]).is_some());
            for j in 0..i {
                assert_ne!(ids[i], ids[j], "no duplicates in pre-order");
            }
        }
    }

    #[test]
    fn subtree_ids_are_bounded_by_extent() {
        let (tree, _) = sentence_with_hole();
        let sentence = tree.node(tree.root()).children[0];
        // word + hole + period + the sentence itself = 4 nodes
        assert_eq!(tree.subtree_ids(sentence).len(), 4);
    }

    #[test]
    fn unfinished_tree_reports_its_holes() {
        let (tree, hole) = sentence_with_hole();
        assert!(!tree.is_finished());
        assert!(tree.holes().contains(&hole));
    }

    #[test]
    fn fill_hole_finishes_the_tree_and_leaves_the_receiver() {
        let (tree, hole) = sentence_with_hole();
        let replacement = wrapped(NodeType::TOKEN, Span::new(5, 6).expect("replacement span"));

        let refilled = tree.fill_hole(hole, &replacement).expect("fill");
        assert!(refilled.is_finished());
        refilled.check().expect("filled tree is well formed");
        // 5 original - 1 hole + 1 replacement body (the replacement's own
        // Root wrapper is not spliced in) = 5
        assert_eq!(refilled.pre_order_ids().len(), 5);
        // the original is untouched (INV-6)
        assert!(!tree.is_finished());
        assert!(tree.holes().contains(&hole));
        // the sentence still has exactly three children
        let sentence = refilled.node(refilled.root()).children[0];
        assert_eq!(refilled.node(sentence).children.len(), 3);
    }

    #[test]
    fn json_round_trip_preserves_the_tree_and_dialect_opacity() {
        let (tree, _) = sentence_with_hole();
        // G-1: structural identity through a standard serde format.
        let json = serde_json::to_string(&tree).expect("serialize tree");
        let decoded = serde_json::from_str::<Tree>(&json).expect("deserialize tree");
        assert_eq!(decoded, tree);
        decoded.check().expect("round-tripped tree is well formed");

        // G-2: an unknown-dialect node survives the round trip unchanged.
        let mut b = TreeBuilder::new();
        let opaque = b
            .push_leaf(
                NodeType::dialect(crate::DialectId::TSX, 0xAA),
                Span::EMPTY,
                Vec::new(),
            )
            .expect("opaque dialect node");
        let root = b
            .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[opaque])
            .expect("root");
        let opaque_tree = b.finish(root).expect("opaque tree");
        let json2 = serde_json::to_string(&opaque_tree).expect("serialize");
        let decoded2 = serde_json::from_str::<Tree>(&json2).expect("deserialize");
        assert_eq!(decoded2, opaque_tree);
        assert_eq!(
            decoded2.node(opaque_node(&decoded2)).node_type.dialect,
            crate::DialectId::TSX,
        );
    }

    fn opaque_node(tree: &Tree) -> NodeId {
        tree.node(tree.root()).children[0]
    }

    #[test]
    fn fill_hole_rejects_a_type_mismatch() {
        let (tree, hole) = sentence_with_hole();
        // hole expects a Token; a Sentence body is a mismatch
        let replacement = wrapped(NodeType::SENTENCE, Span::new(5, 10).expect("span"));
        let err = tree
            .fill_hole(hole, &replacement)
            .expect_err("expected Token");
        assert!(matches!(err, TreeError::TypeMismatch { .. }));
    }

    #[test]
    fn close_hole_removes_the_hole() {
        let (tree, hole) = sentence_with_hole();
        let closed = tree.close_hole(hole).expect("close");
        assert!(closed.is_finished());
        closed.check().expect("closed tree is well formed");
        let sentence = closed.node(closed.root()).children[0];
        assert_eq!(closed.node(sentence).children.len(), 2);
    }

    #[test]
    fn replacing_the_root_is_rejected() {
        let (tree, _) = sentence_with_hole();
        let replacement = wrapped(NodeType::DISCOURSE, Span::new(0, 6).expect("span"));
        let err = tree
            .replace_subtree(tree.root(), &replacement)
            .expect_err("cannot replace the root");
        assert!(matches!(err, TreeError::CannotReplaceRoot { .. }));
    }

    #[test]
    fn serialize_missing_node_is_an_unknown_node_error() {
        let (tree, _) = sentence_with_hole();
        let unknown = NodeId::new(999);
        let err = tree
            .fill_hole(unknown, &wrapped(NodeType::TOKEN, Span::EMPTY))
            .expect_err("unknown");
        assert!(matches!(err, TreeError::UnknownNode { .. }));
    }
}
