use std::collections::{HashMap, HashSet};

use super::{AttributeValue, Node, NodeId, NodeType, Span, Tree, TreeError};

/// Assembles trees bottom-up: children are pushed before the node that
/// contains them, so arena order is post-order; an explicit pre-order
/// traversal is reconstructed by [`Tree::pre_order_ids`](super::tree::Tree::pre_order_ids).
///
/// The builder validates span order, span containment (INV-4), undisputed
/// parent ownership, and attribute uniqueness as it goes; [`finish`](Self::finish)
/// runs the full well-formedness check of spec 0001 §6.
#[derive(Debug, Default, Clone)]
pub struct TreeBuilder {
    nodes: Vec<Node>,
    /// For each arena slot, the single parent that claimed it, or `None`.
    /// Enforces that a node has at most one parent (spec 0001 §4.1).
    parents: Vec<Option<NodeId>>,
}

impl TreeBuilder {
    /// Builds an empty builder.
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of nodes pushed so far.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether no nodes have been pushed.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Pushes one node with ordered children that were pushed earlier.
    ///
    /// Attributes are sorted by key automatically; duplicate keys are an
    /// error. Parsed parents (non-empty span) must contain the spans of
    /// their parsed children.
    pub fn push(
        &mut self,
        node_type: NodeType,
        span: Span,
        attributes: Vec<(String, AttributeValue)>,
        children: &[NodeId],
    ) -> Result<NodeId, TreeError> {
        if span.start > span.end {
            return Err(TreeError::SpanOrder { span });
        }
        let next = self.nodes.len() as u32;
        let id = NodeId::new(next);
        for &child in children {
            if child.index() >= next {
                return Err(TreeError::ChildrenBeforeParent { parent: id, child });
            }
        }
        // A child may appear once per list and may have only one parent. The
        // lists get long — a model vocabulary is one child per token — so the
        // check is a set lookup rather than every pair of children.
        let mut seen: HashSet<NodeId> = HashSet::with_capacity(children.len());
        for &child in children {
            if !seen.insert(child) {
                return Err(TreeError::MultipleParents {
                    child,
                    existing: child,
                });
            }
        }
        for &child in children {
            let owner = self.parents[child.as_usize()];
            if let Some(existing) = owner {
                return Err(TreeError::MultipleParents { child, existing });
            }
        }
        if !span.is_empty() {
            for &child in children {
                let child_span = self.nodes[child.as_usize()].span;
                if !span.contains_span(child_span) {
                    return Err(TreeError::SpanViolation { parent: id, child });
                }
            }
        }
        let attributes = Self::ordered(attributes);
        for k in 1..attributes.len() {
            if attributes[k - 1].0 == attributes[k].0 {
                return Err(TreeError::DuplicateAttribute {
                    key: attributes[k].0.clone(),
                });
            }
        }
        let mut size = 1u32;
        for &child in children {
            let child_size = self.nodes[child.as_usize()].subtree_size;
            size = size
                .checked_add(child_size)
                .ok_or(TreeError::TreeTooLarge { id })?;
        }
        let children_vec = children.to_vec();
        self.nodes.push(Node {
            node_type,
            span,
            attributes,
            children: children_vec,
            subtree_size: size,
        });
        self.parents.push(None);
        for &child in children {
            self.parents[child.as_usize()] = Some(id);
        }
        Ok(id)
    }

    /// Convenience wrapper: pushes a leaf (no children).
    pub fn push_leaf(
        &mut self,
        node_type: NodeType,
        span: Span,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Result<NodeId, TreeError> {
        self.push(node_type, span, attributes, &[])
    }

    /// Copies the subtree of `tree` under `from` into this builder, with every
    /// span moved `offset` bytes later and `attributes` added to its top node,
    /// and returns the copy's top node. A tree read from part of a larger
    /// source (a formula inside a sentence) is placed where that part is, and
    /// the `language` it was read in is restated on its top node so the
    /// embedded language opens there.
    pub fn graft(
        &mut self,
        tree: &Tree,
        from: NodeId,
        offset: u64,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Result<NodeId, TreeError> {
        self.graft_mapped(tree, from, &|at| at.checked_add(offset), attributes)
    }

    /// Copies the subtree of `tree` under `from` like [`graft`](Self::graft),
    /// with every span offset moved by `place` instead of by a constant. A
    /// tree read from the decoded value of a string literal is placed over the
    /// literal as written: `place` takes an offset in the decoded text to the
    /// offset in the source, so a token holding a decoded `"` covers the `\"`
    /// that wrote it and the leaves still reproduce the source byte for byte.
    /// `place` must be monotonic; a `None` is a span error.
    pub fn graft_mapped(
        &mut self,
        tree: &Tree,
        from: NodeId,
        place: &dyn Fn(u64) -> Option<u64>,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Result<NodeId, TreeError> {
        tree.try_node(from)
            .ok_or(TreeError::UnknownNode { id: from })?;
        // Post-order, so every child is copied before its parent.
        let mut order = Vec::new();
        let mut stack = vec![(from, false)];
        while let Some((id, expanded)) = stack.pop() {
            if expanded {
                order.push(id);
                continue;
            }
            stack.push((id, true));
            for &child in tree.node(id).children.iter().rev() {
                stack.push((child, false));
            }
        }
        // Copies are pushed in order, so each one's identifier is known before
        // it is pushed, and a reference between copied nodes can be moved to
        // the copy it means.
        let mark = self.len();
        let copies: HashMap<NodeId, NodeId> = order
            .iter()
            .enumerate()
            .map(|(index, &id)| (id, NodeId::new((mark + index) as u32)))
            .collect();
        let result = self.graft_in_order(tree, from, place, attributes, &order, &copies);
        if result.is_err() {
            // Nothing half-copied stays behind to make the tree unreachable.
            self.truncate(mark);
        }
        result
    }

    /// Pushes the copies of `order` for `graft`.
    fn graft_in_order(
        &mut self,
        tree: &Tree,
        from: NodeId,
        place: &dyn Fn(u64) -> Option<u64>,
        attributes: Vec<(String, AttributeValue)>,
        order: &[NodeId],
        copies: &HashMap<NodeId, NodeId>,
    ) -> Result<NodeId, TreeError> {
        let mut attributes = Some(attributes);
        for &id in order {
            let node = tree.node(id);
            let children: Vec<NodeId> = node.children.iter().map(|child| copies[child]).collect();
            let moved = |at: u64| place(at).ok_or(TreeError::SpanOrder { span: node.span });
            let span = Span::new(moved(node.span.start)?, moved(node.span.end)?)
                .ok_or(TreeError::SpanOrder { span: node.span })?;
            let mut merged = Vec::with_capacity(node.attributes.len());
            for (key, value) in &node.attributes {
                let value = match value {
                    // A reference outside the subtree has nothing to point
                    // to in this builder.
                    AttributeValue::NodeRef(target) => AttributeValue::NodeRef(
                        *copies
                            .get(target)
                            .ok_or(TreeError::UnknownNode { id: *target })?,
                    ),
                    other => other.clone(),
                };
                merged.push((key.clone(), value));
            }
            if id == from {
                for (key, value) in attributes.take().unwrap_or_default() {
                    merged.retain(|(known, _)| *known != key);
                    merged.push((key, value));
                }
            }
            let copy = self.push(node.node_type, span, merged, &children)?;
            debug_assert_eq!(copy, copies[&id]);
        }
        Ok(copies[&from])
    }

    /// A node already pushed, if it exists.
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.as_usize())
    }

    /// The span of a node already pushed, if it exists.
    pub fn span_of(&self, id: NodeId) -> Option<Span> {
        self.nodes.get(id.as_usize()).map(|node| node.span)
    }

    /// Discards every node pushed after the first `len`, as if they had never
    /// been pushed: a reader that tried one interpretation and failed rolls
    /// back to where it began. Nodes kept are released by any discarded parent
    /// that claimed them.
    pub fn truncate(&mut self, len: usize) {
        if len >= self.nodes.len() {
            return;
        }
        for node in &self.nodes[len..] {
            for child in &node.children {
                if child.as_usize() < len {
                    self.parents[child.as_usize()] = None;
                }
            }
        }
        self.nodes.truncate(len);
        self.parents.truncate(len);
    }

    /// Sorts attributes by key (spec 0001 §5.3). Callers are responsible
    /// for passing a keyed list; the sort is stable on duplicate keys, and
    /// duplicates are rejected by the caller-facing [`push`](Self::push)
    /// after the sort.
    pub(crate) fn ordered(
        attributes: Vec<(String, AttributeValue)>,
    ) -> Vec<(String, AttributeValue)> {
        if attributes.len() <= 1 {
            return attributes;
        }
        let mut ordered: Vec<(String, AttributeValue)> = Vec::new();
        for pair in attributes {
            let mut index: usize = 0;
            while index < ordered.len() && ordered[index].0 < pair.0 {
                index += 1;
            }
            ordered.insert(index, pair);
        }
        ordered
    }

    /// Finalizes the tree rooted at `root`, running the full
    /// well-formedness check. Nodes not reachable from `root` are an
    /// error — the builder models exactly one tree.
    pub fn finish(self, root: NodeId) -> Result<Tree, TreeError> {
        if root.as_usize() >= self.nodes.len() {
            return Err(TreeError::UnknownNode { id: root });
        }
        let tree = Tree::from_parts(self.nodes, root);
        tree.check()?;
        Ok(tree)
    }
}

#[cfg(test)]
mod tests {
    use super::NodeType;
    use super::Span;
    use super::{NodeId, TreeBuilder, TreeError};

    #[test]
    fn child_pushed_before_parent_is_valid_and_forward_ids_are_not() {
        let mut builder = TreeBuilder::new();
        let is_empty_early = builder.is_empty();
        let child = builder
            .push_leaf(NodeType::TOKEN, Span::EMPTY, Vec::new())
            .expect("child");
        let parent = builder
            .push(NodeType::SENTENCE, Span::EMPTY, Vec::new(), &[child])
            .expect("parent after child");
        assert!(is_empty_early);
        assert_eq!(child.index(), 0);
        assert_eq!(parent.index(), 1);
        let err = builder
            .push(
                NodeType::SENTENCE,
                Span::EMPTY,
                Vec::new(),
                &[NodeId::new(9)],
            )
            .expect_err("child id 9 does not exist yet");
        assert!(matches!(err, TreeError::ChildrenBeforeParent { .. }));
    }

    #[test]
    fn a_wide_child_list_is_checked_once() {
        // A model vocabulary is one child per token, so the duplicate check has
        // to be a set lookup rather than every pair of children.
        let mut builder = TreeBuilder::new();
        let children: Vec<NodeId> = (0..10_000)
            .map(|_| {
                builder
                    .push_leaf(NodeType::TOKEN, Span::EMPTY, Vec::new())
                    .expect("token")
            })
            .collect();

        let parent = builder
            .push(NodeType::GROUP, Span::EMPTY, Vec::new(), &children)
            .expect("a wide parent");
        assert_eq!(builder.len(), 10_001);
        assert_eq!(builder.len(), parent.index() as usize + 1);
    }

    #[test]
    fn rejects_a_node_reference_outside_the_arena() {
        let mut builder = TreeBuilder::new();
        let token = builder
            .push_leaf(NodeType::TOKEN, Span::EMPTY, Vec::new())
            .expect("token");
        let root = builder
            .push(
                NodeType::ROOT,
                Span::EMPTY,
                vec![(
                    "link".to_string(),
                    super::AttributeValue::NodeRef(NodeId::new(999)),
                )],
                &[token],
            )
            .expect("root");

        let error = builder
            .finish(root)
            .expect_err("a dangling reference is not a tree");
        assert!(matches!(error, TreeError::UnknownNode { .. }), "{error:?}");
    }

    #[test]
    fn rejects_duplicate_attribute_keys() {
        let mut builder = TreeBuilder::new();
        let err = builder
            .push_leaf(
                NodeType::TOKEN,
                Span::new(0, 1).expect("ordered"),
                vec![
                    (
                        "kind".to_string(),
                        super::AttributeValue::Text("word".to_string()),
                    ),
                    (
                        "kind".to_string(),
                        super::AttributeValue::Text("other".to_string()),
                    ),
                ],
            )
            .expect_err("duplicate key");
        assert!(matches!(err, TreeError::DuplicateAttribute { key } if key == "kind"));
    }

    #[test]
    fn rejects_span_violations_at_push_time() {
        let mut builder = TreeBuilder::new();
        let escaped = builder
            .push_leaf(
                NodeType::TOKEN,
                Span::new(12, 20).expect("ordered"),
                Vec::new(),
            )
            .expect("child");
        let err = builder
            .push(
                NodeType::SENTENCE,
                Span::new(0, 10).expect("ordered"),
                Vec::new(),
                &[escaped],
            )
            .expect_err("child span escapes parent span");
        assert!(matches!(err, TreeError::SpanViolation { .. }));
    }

    #[test]
    fn truncation_rolls_back_and_releases_claimed_children() {
        let mut builder = TreeBuilder::new();
        let kept = builder
            .push_leaf(
                NodeType::TOKEN,
                Span::new(0, 1).expect("ordered"),
                Vec::new(),
            )
            .expect("leaf");
        let mark = builder.len();
        builder
            .push(
                NodeType::GROUP,
                Span::new(0, 1).expect("ordered"),
                Vec::new(),
                &[kept],
            )
            .expect("discarded parent");
        builder.truncate(mark);
        assert_eq!(builder.len(), mark);
        assert_eq!(builder.span_of(kept), Span::new(0, 1));
        let root = builder
            .push(
                NodeType::ROOT,
                Span::new(0, 1).expect("ordered"),
                Vec::new(),
                &[kept],
            )
            .expect("the kept leaf is free to claim again");
        builder.finish(root).expect("one tree");
    }

    #[test]
    fn sorts_attributes_by_key() {
        let mut builder = TreeBuilder::new();
        let token = builder
            .push_leaf(
                NodeType::TOKEN,
                Span::new(0, 1).expect("ordered"),
                vec![
                    (
                        "kind".to_string(),
                        super::AttributeValue::Text("word".to_string()),
                    ),
                    (
                        "lang".to_string(),
                        super::AttributeValue::Text("en".to_string()),
                    ),
                ],
            )
            .expect("leaf");
        let root = builder
            .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[token])
            .expect("root");
        let tree = builder.finish(root).expect("wrapped tree");
        let node = tree.node(token);
        assert_eq!(node.attributes[0].0, "kind");
        assert_eq!(node.attributes[1].0, "lang");
    }
}
