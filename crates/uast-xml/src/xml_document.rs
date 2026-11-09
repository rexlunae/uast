//! Reading names, attributes and text back out of an XML tree.

use std::borrow::Cow;

use uast_core::{AttributeValue, NodeId, NodeType, Tree, XmlNode};

/// An XML tree together with the source it spans.
///
/// The tree keeps names and literal text as spans, so reading them needs the
/// source; this view pairs the two and answers the questions a format reader
/// asks of an element. Names are compared by local name and namespace, the
/// way XML defines element and attribute identity.
#[derive(Debug, Clone)]
pub struct XmlDocument<'a> {
    source: &'a str,
    tree: Tree,
}

impl<'a> XmlDocument<'a> {
    /// Pairs a tree with the source it was read from.
    pub fn new(source: &'a str, tree: Tree) -> Self {
        Self { source, tree }
    }

    /// The source text.
    pub fn source(&self) -> &'a str {
        self.source
    }

    /// The tree.
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// The tree, giving up the view.
    pub fn into_tree(self) -> Tree {
        self.tree
    }

    /// The XML kind of a node, or `None` for a token or a foreign node.
    pub fn kind(&self, id: NodeId) -> Option<XmlNode> {
        XmlNode::from_type(self.tree.node(id).node_type)
    }

    /// The text a node spans.
    pub fn slice(&self, id: NodeId) -> &'a str {
        let span = self.tree.node(id).span;
        &self.source[span.start as usize..span.end as usize]
    }

    /// The document's root element.
    pub fn root_element(&self) -> NodeId {
        let document = self.tree.body().expect("an XML tree has a document body");
        self.tree
            .node(document)
            .children
            .iter()
            .copied()
            .find(|&child| self.kind(child) == Some(XmlNode::Element))
            .expect("a well-formed document has a root element")
    }

    /// The qualified name of an element or attribute, as written (`m:mi`).
    pub fn name(&self, id: NodeId) -> Option<&'a str> {
        let holder = match self.kind(id)? {
            XmlNode::Element => self.tree.node(id).children[0],
            XmlNode::Attribute => id,
            _ => return None,
        };
        self.tree
            .node(holder)
            .children
            .iter()
            .copied()
            .find(|&child| self.is_token(child, "word"))
            .map(|token| self.slice(token))
    }

    /// The local part of the name, after any prefix.
    pub fn local_name(&self, id: NodeId) -> Option<&'a str> {
        self.name(id)
            .map(|name| name.split_once(':').map_or(name, |(_, local)| local))
    }

    /// The namespace an element's or attribute's name is in.
    pub fn namespace(&self, id: NodeId) -> Option<&str> {
        self.tree
            .node(id)
            .attribute("namespace")
            .and_then(AttributeValue::as_text)
    }

    /// Whether the element or attribute has this local name and namespace.
    pub fn is(&self, id: NodeId, namespace: Option<&str>, local: &str) -> bool {
        self.local_name(id) == Some(local) && self.namespace(id) == namespace
    }

    /// An element's attributes, in document order.
    pub fn attributes(&self, element: NodeId) -> Vec<NodeId> {
        if self.kind(element) != Some(XmlNode::Element) {
            return Vec::new();
        }
        let tag = self.tree.node(element).children[0];
        self.tree
            .node(tag)
            .children
            .iter()
            .copied()
            .filter(|&child| self.kind(child) == Some(XmlNode::Attribute))
            .collect()
    }

    /// The attribute with this local name and namespace.
    pub fn attribute(
        &self,
        element: NodeId,
        namespace: Option<&str>,
        local: &str,
    ) -> Option<NodeId> {
        self.attributes(element)
            .into_iter()
            .find(|&attribute| self.is(attribute, namespace, local))
    }

    /// The decoded value of the un-namespaced attribute `local`.
    pub fn attribute_value(&self, element: NodeId, local: &str) -> Option<Cow<'a, str>> {
        self.attribute(element, None, local)
            .map(|attribute| self.value(attribute))
    }

    /// The decoded value of an attribute, or the decoded text of a `Text`,
    /// `CData` or `Reference` node.
    pub fn value(&self, id: NodeId) -> Cow<'a, str> {
        let node = self.tree.node(id);
        match self.kind(id) {
            Some(XmlNode::Attribute) => node
                .children
                .iter()
                .copied()
                .find(|&child| self.kind(child) == Some(XmlNode::Text))
                .map_or(Cow::Borrowed(""), |text| self.value(text)),
            Some(XmlNode::Text | XmlNode::Reference) => match node.attribute("value") {
                Some(AttributeValue::Text(value)) => Cow::Owned(value.clone()),
                _ if self.kind(id) == Some(XmlNode::Reference) => Cow::Borrowed(""),
                _ => Cow::Borrowed(self.slice(id)),
            },
            Some(XmlNode::CData) => match node.attribute("value") {
                Some(AttributeValue::Text(value)) => Cow::Owned(value.clone()),
                _ => {
                    let text = self.slice(id);
                    Cow::Borrowed(&text["<![CDATA[".len()..text.len() - "]]>".len()])
                }
            },
            _ => Cow::Borrowed(""),
        }
    }

    /// An element's child elements, in document order.
    pub fn child_elements(&self, element: NodeId) -> Vec<NodeId> {
        if self.kind(element) != Some(XmlNode::Element) {
            return Vec::new();
        }
        self.tree
            .node(element)
            .children
            .iter()
            .copied()
            .filter(|&child| self.kind(child) == Some(XmlNode::Element))
            .collect()
    }

    /// The first child element with this local name and namespace.
    pub fn child(&self, element: NodeId, namespace: Option<&str>, local: &str) -> Option<NodeId> {
        self.child_elements(element)
            .into_iter()
            .find(|&child| self.is(child, namespace, local))
    }

    /// The character data directly inside an element (text and CDATA, not
    /// that of nested elements), decoded.
    pub fn text(&self, element: NodeId) -> String {
        if self.kind(element) != Some(XmlNode::Element) {
            return String::new();
        }
        self.tree
            .node(element)
            .children
            .iter()
            .copied()
            .filter(|&child| matches!(self.kind(child), Some(XmlNode::Text | XmlNode::CData)))
            .map(|child| self.value(child))
            .collect()
    }

    fn is_token(&self, id: NodeId, kind: &str) -> bool {
        let node = self.tree.node(id);
        node.node_type == NodeType::TOKEN
            && node.attribute("kind").and_then(AttributeValue::as_text) == Some(kind)
    }
}
