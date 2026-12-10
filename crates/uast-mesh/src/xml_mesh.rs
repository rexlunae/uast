//! An XML tree on its way into the mesh dialect: the elements a format
//! defines are marked with a mesh kind, and the tree is then copied with
//! those elements re-typed.

use std::collections::HashMap;

use uast_core::{
    AttributeKey, AttributeName, AttributeValue, MeshNode, NodeId, NodeType, Tree, TreeBuilder,
    TreeError,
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

/// An XML document and the mesh kinds its elements will take.
pub(crate) struct XmlMesh<'a> {
    pub(crate) xml: XmlDocument<'a>,
    /// The namespace of the format's own elements; an element in any other
    /// namespace is an extension and stays XML.
    namespace: Option<String>,
    retype: HashMap<NodeId, (MeshNode, Attributes)>,
}

impl<'a> XmlMesh<'a> {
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

    pub(crate) fn offset(&self, id: NodeId) -> u64 {
        self.xml.tree().node(id).span.start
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

    /// The first child element with this local name.
    pub(crate) fn element(&self, element: NodeId, local: &str) -> Option<NodeId> {
        self.elements(element, local).into_iter().next()
    }

    /// The elements with local name `item` inside the first `list` child,
    /// as `vertices` holds `vertex`.
    pub(crate) fn listed(&self, element: NodeId, list: &str, item: &str) -> Vec<NodeId> {
        self.element(element, list)
            .map(|list| self.elements(list, item))
            .unwrap_or_default()
    }

    /// Re-types `element` as `kind`, with `attributes` ahead of its own.
    pub(crate) fn mark(&mut self, element: NodeId, kind: MeshNode, attributes: Attributes) {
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
