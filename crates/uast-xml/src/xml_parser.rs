use serde::{Deserialize, Serialize};
use uast_core::{AttributeKey, AttributeValue, NodeType, SourceLanguage, Span, Tree, Uast};

use crate::xml_reader::Reader;
use crate::{XmlDocument, XmlError};

/// A reader for XML 1.0 into the `xml` dialect.
///
/// The tree is lossless: every byte is in exactly one token, so concatenating
/// the tokens in order gives the document back. Well-formedness is checked —
/// matching tags, unique attributes, declared prefixes, legal characters and
/// references — and a document that fails is refused with the offset where it
/// fails. A DTD is not validated; its internal subset is read only for the
/// general entities it declares, so that references to them decode. A
/// reference to an entity declared elsewhere (an external DTD, or an HTML or
/// MathML entity set) stays in the tree undecoded, and its `Text` says
/// `complete = false`, so a reader that knows the entity set can finish it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct XmlParser;

impl XmlParser {
    /// Reads one document into a tree under a `Root` whose language is
    /// `code:xml`.
    pub fn parse_tree(source: &str) -> Result<Tree, XmlError> {
        let mut reader = Reader::new(source);
        let body = reader.document()?;
        let root = reader.builder.push(
            NodeType::ROOT,
            Span::new(0, source.len() as u64).unwrap_or(Span::EMPTY),
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text(SourceLanguage::XML.to_string()),
            )],
            &[body],
        )?;
        Ok(reader.builder.finish(root)?)
    }

    /// Reads one document into the envelope.
    pub fn parse(source: &str) -> Result<Uast, XmlError> {
        Self::parse_tree(source).map(Uast::Tree)
    }

    /// Reads one document into a view that answers names, attributes and text.
    pub fn read(source: &str) -> Result<XmlDocument<'_>, XmlError> {
        Self::parse_tree(source).map(|tree| XmlDocument::new(source, tree))
    }
}
