//! Builds a Modelica tree as the reader walks the source.

use uast_core::{
    AttributeKey, AttributeName, AttributeValue, NodeId, NodeType, Span, TokenKind, Tree,
    TreeBuilder,
};

use crate::ModelicaError;
use crate::modelica_plan_frame::ModelicaPlanFrame;
use crate::modelica_planned_node::ModelicaPlannedNode;

/// A text attribute.
pub(crate) fn text(key: impl AttributeName, value: impl Into<String>) -> (String, AttributeValue) {
    (
        key.attribute_name().to_owned(),
        AttributeValue::Text(value.into()),
    )
}

/// A flag attribute.
pub(crate) fn flag(key: &str, value: bool) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Flag(value))
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
}

/// The nodes in push order and the stack of open ones. Nodes are pushed into
/// a [`TreeBuilder`] only at the end, in the same order, so the index of a
/// planned node is its [`NodeId`], and a node's type and attributes can
/// still change once it is closed.
pub(crate) struct ModelicaPlan {
    nodes: Vec<ModelicaPlannedNode>,
    frames: Vec<ModelicaPlanFrame>,
}

impl ModelicaPlan {
    /// A plan with the stored definition, the whole file, open.
    pub(crate) fn new() -> Self {
        Self {
            nodes: Vec::new(),
            frames: vec![ModelicaPlanFrame::new(NodeType::MODULE, Vec::new())],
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
        self.nodes.push(ModelicaPlannedNode {
            node_type: NodeType::TOKEN,
            span: span(start, end),
            attributes,
            children: Vec::new(),
        });
        self.top().add(index, start, end);
        index
    }

    /// Opens a node; what is added next goes inside it.
    pub(crate) fn open(&mut self, node_type: NodeType, attributes: Vec<(String, AttributeValue)>) {
        self.frames
            .push(ModelicaPlanFrame::new(node_type, attributes));
    }

    /// Re-types the innermost open node.
    pub(crate) fn retype_open(&mut self, node_type: NodeType) {
        self.top().node_type = node_type;
    }

    /// Re-types a node already closed.
    pub(crate) fn retype(&mut self, index: usize, node_type: NodeType) {
        self.nodes[index].node_type = node_type;
    }

    /// Adds an attribute to the innermost open node.
    pub(crate) fn attribute(&mut self, attribute: (String, AttributeValue)) {
        self.top().attributes.push(attribute);
    }

    /// Adds an attribute to a node already closed.
    pub(crate) fn set(&mut self, index: usize, attribute: (String, AttributeValue)) {
        self.nodes[index].attributes.push(attribute);
    }

    /// Closes the innermost open node and adds it to its parent; its index.
    /// A node spans its first child to its last.
    pub(crate) fn close(&mut self) -> usize {
        let frame = self.frames.pop().expect("a node is open");
        let start = frame.start.unwrap_or(frame.end);
        let index = self.nodes.len();
        self.nodes.push(ModelicaPlannedNode {
            node_type: frame.node_type,
            span: span(start, frame.end),
            attributes: frame.attributes,
            children: frame.children,
        });
        self.top().add(index, start, frame.end);
        index
    }

    /// How many nodes are open below the stored definition.
    pub(crate) fn depth(&self) -> usize {
        self.frames.len() - 1
    }

    fn top(&mut self) -> &mut ModelicaPlanFrame {
        self.frames
            .last_mut()
            .expect("the stored definition is always open")
    }

    /// Closes every node and the stored definition, puts it under a root in
    /// `language`, and builds the tree.
    pub(crate) fn finish(mut self, length: usize, language: &str) -> Result<Tree, ModelicaError> {
        while self.depth() > 0 {
            self.close();
        }
        let frame = self.frames.pop().expect("the stored definition is open");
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
        let file = builder.push(
            frame.node_type,
            whole,
            frame.attributes,
            &ids(&frame.children),
        )?;
        let root = builder.push(
            NodeType::ROOT,
            whole,
            vec![text(AttributeKey::Language, language)],
            &[file],
        )?;
        Ok(builder.finish(root)?)
    }
}
