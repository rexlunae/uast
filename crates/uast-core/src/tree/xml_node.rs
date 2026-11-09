//! The node vocabulary of the XML dialect.

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of an XML document.
///
/// XML is the syntax under a large family of formats — MathML, SVG, FMI model
/// descriptions, SBML, CellML, URDF, KML, GML — so its tree is the substrate
/// those readers map from. Every byte of a document lies in exactly one token,
/// so a document reads back byte for byte, and every tag, attribute, text run,
/// reference, comment, CDATA section and processing instruction is a node with
/// the span it was read from. Names are read from the source through their
/// spans rather than copied; what the source does *not* say directly is an
/// attribute — the namespace a prefix resolves to, and the decoded value of
/// text that holds references.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum XmlNode {
    /// The whole document: the prolog, one root element, and the comments, processing instructions and whitespace around it.
    Document,
    /// The XML declaration, `<?xml version="1.0" encoding="UTF-8"?>`, whose pseudo-attributes are `Attribute` children.
    Declaration,
    /// A document type declaration, kept whole as one token; the general entities its internal subset declares are what entity references resolve to.
    Doctype,
    /// One element: a `StartTag`, its content and an `EndTag`, or a lone `EmptyTag`. Carries `namespace` when its name is in one.
    Element,
    /// `<name attributes>`: the element's name token and its `Attribute` children.
    StartTag,
    /// `</name>`.
    EndTag,
    /// `<name attributes/>`, an element with no content.
    EmptyTag,
    /// `name="value"`. Carries `namespace` when its name is in one, and its value as a `Text` child between the quotes.
    Attribute,
    /// A run of character data. Its literal pieces are tokens and its references are `Reference` children; `value` carries the decoded text when it differs from the source, and `complete = false` says a reference in it could not be resolved.
    Text,
    /// An entity or character reference, `&amp;` or `&#x3B1;`, with `value` holding what it stands for when it is known.
    Reference,
    /// A CDATA section, whose content is character data taken literally.
    CData,
    /// A comment, `<!-- … -->`.
    Comment,
    /// `<?target data?>`.
    ProcessingInstruction,
}

impl XmlNode {
    /// Every kind, in type-id order.
    pub const ALL: [Self; 13] = [
        Self::Document,
        Self::Declaration,
        Self::Doctype,
        Self::Element,
        Self::StartTag,
        Self::EndTag,
        Self::EmptyTag,
        Self::Attribute,
        Self::Text,
        Self::Reference,
        Self::CData,
        Self::Comment,
        Self::ProcessingInstruction,
    ];

    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Document => "Document",
            Self::Declaration => "Declaration",
            Self::Doctype => "Doctype",
            Self::Element => "Element",
            Self::StartTag => "StartTag",
            Self::EndTag => "EndTag",
            Self::EmptyTag => "EmptyTag",
            Self::Attribute => "Attribute",
            Self::Text => "Text",
            Self::Reference => "Reference",
            Self::CData => "CData",
            Self::Comment => "Comment",
            Self::ProcessingInstruction => "ProcessingInstruction",
        }
    }

    /// The kind a spec name names, the inverse of [`XmlNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Document => 0x01,
            Self::Declaration => 0x02,
            Self::Doctype => 0x03,
            Self::Element => 0x04,
            Self::StartTag => 0x05,
            Self::EndTag => 0x06,
            Self::EmptyTag => 0x07,
            Self::Attribute => 0x08,
            Self::Text => 0x09,
            Self::Reference => 0x0A,
            Self::CData => 0x0B,
            Self::Comment => 0x0C,
            Self::ProcessingInstruction => 0x0D,
        };

        NodeType::dialect(DialectId::XML, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::XML {
            return None;
        }
        Self::ALL
            .into_iter()
            .find(|kind| kind.node_type().type_id == node_type.type_id)
    }
}

#[cfg(test)]
mod tests {
    use super::XmlNode;
    use crate::{DialectId, NodeType};

    #[test]
    fn kinds_round_trip_through_names_and_types() {
        for kind in XmlNode::ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::XML);
            assert_eq!(XmlNode::from_type(node_type), Some(kind), "{kind:?}");
            assert_eq!(XmlNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            XmlNode::from_type(NodeType::dialect(DialectId::XML, 0x7F)),
            None
        );
        assert_eq!(
            XmlNode::from_type(NodeType::dialect(DialectId::FAT, 0x01)),
            None
        );
    }
}
