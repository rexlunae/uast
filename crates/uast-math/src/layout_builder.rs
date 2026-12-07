//! Building a formula's layout tree, shared by the readers.

use uast_core::{
    AttributeKey, AttributeValue, MathNode, NodeId, NodeType, OperatorClass, OperatorForm, Span,
    TokenKind, Tree, TreeBuilder, TreeError,
};

/// A [`TreeBuilder`] that speaks the math dialect: tokens, leaves and
/// structures over byte ranges of one source.
#[derive(Debug, Default)]
pub(crate) struct LayoutBuilder {
    builder: TreeBuilder,
}

/// Attributes as the builder takes them.
pub(crate) type Attributes = Vec<(String, AttributeValue)>;

impl LayoutBuilder {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// A syntax or trivia token over `start..end`.
    pub(crate) fn token(
        &mut self,
        kind: TokenKind,
        start: usize,
        end: usize,
    ) -> Result<NodeId, TreeError> {
        self.builder.push_leaf(
            NodeType::TOKEN,
            span(start, end),
            vec![AttributeKey::Kind.text(kind.as_str())],
        )
    }

    /// A leaf of the math dialect whose `value` is the symbol meant.
    pub(crate) fn leaf(
        &mut self,
        kind: MathNode,
        start: usize,
        end: usize,
        value: &str,
        mut attributes: Attributes,
    ) -> Result<NodeId, TreeError> {
        attributes.push(("value".into(), AttributeValue::Text(value.into())));
        self.builder
            .push_leaf(kind.node_type(), span(start, end), attributes)
    }

    /// A `Space` leaf `width` eighteenths of an em wide. It has no `value`: the
    /// width is what it means, and the span is how it was written.
    pub(crate) fn space(
        &mut self,
        start: usize,
        end: usize,
        width: i64,
    ) -> Result<NodeId, TreeError> {
        self.builder.push_leaf(
            MathNode::Space.node_type(),
            span(start, end),
            vec![("width".into(), AttributeValue::Integer(width))],
        )
    }

    /// An `Operator` leaf with its class and, when known, its form.
    pub(crate) fn operator(
        &mut self,
        start: usize,
        end: usize,
        value: &str,
        class: OperatorClass,
        form: Option<OperatorForm>,
    ) -> Result<NodeId, TreeError> {
        let mut attributes = vec![("class".into(), text(class.name()))];
        if let Some(form) = form {
            attributes.push(("form".into(), text(form.name())));
        }
        self.leaf(MathNode::Operator, start, end, value, attributes)
    }

    /// A structure over `children`, spanning `start..end`.
    pub(crate) fn node(
        &mut self,
        kind: MathNode,
        start: usize,
        end: usize,
        attributes: Attributes,
        children: &[NodeId],
    ) -> Result<NodeId, TreeError> {
        self.builder
            .push(kind.node_type(), span(start, end), attributes, children)
    }

    /// A core `Error` over `children`: input the reader could not place.
    pub(crate) fn error(
        &mut self,
        start: usize,
        end: usize,
        message: &str,
        children: &[NodeId],
    ) -> Result<NodeId, TreeError> {
        self.builder.push(
            NodeType::ERROR,
            span(start, end),
            vec![(AttributeKey::Message.into(), text(message))],
            children,
        )
    }

    /// Wraps the formula in a `Root` naming its notation (`code:latex`) and finishes the tree.
    pub(crate) fn finish(
        mut self,
        formula: NodeId,
        length: usize,
        language: &str,
    ) -> Result<Tree, TreeError> {
        let root = self.builder.push(
            NodeType::ROOT,
            span(0, length),
            vec![(AttributeKey::Language.into(), text(language))],
            &[formula],
        )?;
        self.builder.finish(root)
    }
}

/// A text attribute value.
pub(crate) fn text(value: &str) -> AttributeValue {
    AttributeValue::Text(value.into())
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
}
