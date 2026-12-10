//! An XML tree on its way into the model dialect: the elements a format
//! defines are marked with a model kind, and the tree is then copied with
//! those elements re-typed.

use std::collections::HashMap;

use uast_core::{
    AttributeKey, AttributeName, AttributeValue, ModelNode, NodeId, NodeType, Span, Tree,
    TreeBuilder, TreeError,
};
use uast_xml::XmlDocument;

pub(crate) type Attributes = Vec<(String, AttributeValue)>;

pub(crate) fn text(key: impl AttributeName, value: impl Into<String>) -> (String, AttributeValue) {
    (
        key.attribute_name().to_owned(),
        AttributeValue::Text(value.into()),
    )
}

pub(crate) fn flag(key: &str, value: bool) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Flag(value))
}

/// The namespace MathML's elements are in.
pub(crate) const MATHML: &str = "http://www.w3.org/1998/Math/MathML";

/// An XML document and the model kinds its elements will take.
pub(crate) struct XmlModel<'a> {
    pub(crate) xml: XmlDocument<'a>,
    /// The namespace of the format's own elements; an element in any other
    /// namespace is an extension and stays XML.
    namespace: Option<String>,
    retype: HashMap<NodeId, (ModelNode, Attributes)>,
}

impl<'a> XmlModel<'a> {
    pub(crate) fn new(xml: XmlDocument<'a>, namespace: Option<&str>) -> Self {
        Self {
            xml,
            namespace: namespace.map(str::to_string),
            retype: HashMap::new(),
        }
    }

    /// Whether an element is in the format's own namespace.
    pub(crate) fn native(&self, id: NodeId) -> bool {
        self.xml.namespace(id) == self.namespace.as_deref()
    }

    /// Whether an element is MathML.
    pub(crate) fn is_mathml(&self, id: NodeId) -> bool {
        self.xml.namespace(id) == Some(MATHML)
    }

    pub(crate) fn offset(&self, id: NodeId) -> u64 {
        self.xml.tree().node(id).span.start
    }

    pub(crate) fn span(&self, id: NodeId) -> Span {
        self.xml.tree().node(id).span
    }

    /// The local name of an element, `""` for anything else.
    pub(crate) fn local(&self, id: NodeId) -> &'a str {
        self.xml.local_name(id).unwrap_or_default()
    }

    /// An un-namespaced attribute's value, trimmed.
    pub(crate) fn value(&self, element: NodeId, name: &str) -> Option<String> {
        self.xml
            .attribute_value(element, name)
            .map(|value| value.trim().to_string())
    }

    /// Where an attribute is, for an issue about it; the element when it is
    /// missing.
    pub(crate) fn at(&self, element: NodeId, name: &str) -> u64 {
        self.xml
            .attribute(element, None, name)
            .map_or_else(|| self.offset(element), |attribute| self.offset(attribute))
    }

    /// The child elements in the format's namespace with this local name.
    pub(crate) fn elements(&self, element: NodeId, local: &str) -> Vec<NodeId> {
        self.xml
            .child_elements(element)
            .into_iter()
            .filter(|&child| self.native(child) && self.local(child) == local)
            .collect()
    }

    /// The child elements in the format's namespace, whatever their name.
    pub(crate) fn native_children(&self, element: NodeId) -> Vec<NodeId> {
        self.xml
            .child_elements(element)
            .into_iter()
            .filter(|&child| self.native(child))
            .collect()
    }

    /// The `math` child elements in the MathML namespace.
    pub(crate) fn maths(&self, element: NodeId) -> Vec<NodeId> {
        self.xml
            .child_elements(element)
            .into_iter()
            .filter(|&child| self.is_mathml(child) && self.local(child) == "math")
            .collect()
    }

    /// The first MathML `math` child.
    pub(crate) fn math(&self, element: NodeId) -> Option<NodeId> {
        self.maths(element).into_iter().next()
    }

    /// The first child element with this local name.
    pub(crate) fn element(&self, element: NodeId, local: &str) -> Option<NodeId> {
        self.elements(element, local).into_iter().next()
    }

    /// The elements with local name `item` inside the first `list` child,
    /// as `listOfSpecies` holds `species`.
    pub(crate) fn listed(&self, element: NodeId, list: &str, item: &str) -> Vec<NodeId> {
        self.element(element, list)
            .map(|list| self.elements(list, item))
            .unwrap_or_default()
    }

    /// Every element below `element` in the format's namespace, in
    /// document order; an extension element's content is not entered.
    pub(crate) fn descendants(&self, element: NodeId) -> Vec<NodeId> {
        let mut found = Vec::new();
        let mut stack: Vec<NodeId> = self.native_children(element).into_iter().rev().collect();
        while let Some(next) = stack.pop() {
            found.push(next);
            stack.extend(self.native_children(next).into_iter().rev());
        }
        found
    }

    /// Re-types `element` as `kind`, with `attributes` ahead of its own.
    pub(crate) fn mark(&mut self, element: NodeId, kind: ModelNode, attributes: Attributes) {
        self.retype.insert(element, (kind, attributes));
    }

    /// Copies the tree with the marked elements re-typed and the root's
    /// language set to `language`.
    pub(crate) fn build(&mut self, language: &str) -> Result<Tree, TreeError> {
        let mut builder = TreeBuilder::new();
        let root = self.xml.tree().root();
        let id = self.copy(&mut builder, root, language)?;
        builder.finish(id)
    }

    fn copy(
        &mut self,
        builder: &mut TreeBuilder,
        id: NodeId,
        language: &str,
    ) -> Result<NodeId, TreeError> {
        let children = self.xml.tree().node(id).children.clone();
        let mut copied = Vec::with_capacity(children.len());
        for child in children {
            copied.push(self.copy(builder, child, language)?);
        }
        let node = self.xml.tree().node(id);
        if node.node_type == NodeType::ROOT {
            return builder.push(
                NodeType::ROOT,
                node.span,
                vec![text(AttributeKey::Language, language)],
                &copied,
            );
        }
        let (node_type, mut attributes) = match self.retype.remove(&id) {
            Some((kind, attributes)) => (kind.node_type(), attributes),
            None => (node.node_type, Vec::new()),
        };
        attributes.extend(node.attributes.iter().cloned());
        builder.push(node_type, node.span, attributes, &copied)
    }
}
