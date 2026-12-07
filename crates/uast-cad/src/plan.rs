//! Builds a cad tree as a reader walks the file.

use uast_core::{
    AttributeKey, AttributeName, AttributeValue, CadNode, NodeId, NodeType, Span, TokenKind, Tree,
    TreeBuilder,
};

use crate::CadError;
use crate::plan_frame::PlanFrame;
use crate::planned_node::PlannedNode;

/// A text attribute.
pub(crate) fn text(key: impl AttributeName, value: impl Into<String>) -> (String, AttributeValue) {
    (
        key.attribute_name().to_owned(),
        AttributeValue::Text(value.into()),
    )
}

/// An integer attribute.
pub(crate) fn integer(key: &str, value: i64) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Integer(value))
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
}

/// The nodes in push order and the stack of open ones. Nodes are pushed into
/// a [`TreeBuilder`] only at the end, in the same order, so the index of a
/// planned node is its [`NodeId`] and an attribute can name a node planned
/// after it.
pub(crate) struct Plan {
    nodes: Vec<PlannedNode>,
    frames: Vec<PlanFrame>,
}

impl Plan {
    /// A plan with the exchange open.
    pub(crate) fn new() -> Self {
        Self {
            nodes: Vec::new(),
            frames: vec![PlanFrame::new(CadNode::Exchange, Vec::new())],
        }
    }

    /// A token over `start..end`, added to the open node; its index.
    pub(crate) fn token(
        &mut self,
        kind: TokenKind,
        start: usize,
        end: usize,
        mut attributes: Vec<(String, AttributeValue)>,
    ) -> usize {
        attributes.push(text("kind", kind.as_str()));
        let index = self.nodes.len();
        self.nodes.push(PlannedNode {
            node_type: NodeType::TOKEN,
            span: span(start, end),
            attributes,
            children: Vec::new(),
        });
        self.top().add(index, start, end);
        index
    }

    /// Opens a node; what is added next goes inside it.
    pub(crate) fn open(&mut self, kind: CadNode, attributes: Vec<(String, AttributeValue)>) {
        self.frames.push(PlanFrame::new(kind, attributes));
    }

    /// Adds an attribute to the innermost open node.
    pub(crate) fn attribute(&mut self, attribute: (String, AttributeValue)) {
        self.top().attributes.push(attribute);
    }

    /// Adds an attribute to a node already planned.
    pub(crate) fn set(&mut self, index: usize, attribute: (String, AttributeValue)) {
        self.nodes[index].attributes.push(attribute);
    }

    /// Closes the innermost open node and adds it to its parent; its index.
    /// A node spans its first child to its last.
    pub(crate) fn close(&mut self) -> usize {
        let frame = self.frames.pop().expect("a node is open");
        let start = frame.start.unwrap_or(frame.end);
        let index = self.nodes.len();
        self.nodes.push(PlannedNode {
            node_type: frame.kind.node_type(),
            span: span(start, frame.end),
            attributes: frame.attributes,
            children: frame.children,
        });
        self.top().add(index, start, frame.end);
        index
    }

    /// How many nodes are open below the exchange.
    pub(crate) fn depth(&self) -> usize {
        self.frames.len() - 1
    }

    fn top(&mut self) -> &mut PlanFrame {
        self.frames.last_mut().expect("the exchange is always open")
    }

    /// Closes every node and the exchange, puts it under a root in
    /// `language`, and builds the tree.
    pub(crate) fn finish(mut self, length: usize, language: String) -> Result<Tree, CadError> {
        while self.depth() > 0 {
            self.close();
        }
        let frame = self.frames.pop().expect("the exchange is open");
        let whole = span(0, length);
        let mut builder = TreeBuilder::new();
        let ids = |children: &[usize]| -> Vec<NodeId> {
            children
                .iter()
                .map(|&index| NodeId::new(index as u32))
                .collect()
        };
        for node in self.nodes {
            builder.push(
                node.node_type,
                node.span,
                node.attributes,
                &ids(&node.children),
            )?;
        }
        let exchange = builder.push(
            CadNode::Exchange.node_type(),
            whole,
            frame.attributes,
            &ids(&frame.children),
        )?;
        let root = builder.push(
            NodeType::ROOT,
            whole,
            vec![text(AttributeKey::Language, language)],
            &[exchange],
        )?;
        Ok(builder.finish(root)?)
    }
}
