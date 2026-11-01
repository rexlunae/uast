//! Asking any tree-shaped value what language it is written in.

use crate::language::LanguageTag;
use crate::tree::{DialectId, Tree};

/// A value that knows which grammar dialect, and which natural language, it
/// was produced from.
///
/// Implemented for the shapes that can answer the question differently — a
/// parsed [`Tree`], a tree fragment, a stream segment — because they do not
/// all hold the answer in the same place. Callers ask the question through
/// this trait instead of reading a loosely-typed attribute and hoping it
/// holds what they expect.
///
/// `dialect` is grammar identity and `natural_language` is human language;
/// they are different concepts, and a tree may have one without the other.
pub trait LanguageBearing {
    /// The grammar dialect, taken from the tree's node types.
    fn dialect(&self) -> Option<DialectId> {
        None
    }

    /// The natural language, when the dialect writes one.
    fn natural_language(&self) -> Option<LanguageTag> {
        None
    }

    /// The language attribute a root node carries, parsed into a tag.
    ///
    /// The attribute is text on the wire (spec 0001 §5.3 admits four value
    /// kinds, none of them a language), so it is parsed once here and never
    /// handed on as a string.
    fn language_attribute(&self) -> Option<LanguageTag> {
        None
    }
}

impl LanguageBearing for Tree {
    /// The dialect of the root's node type.
    ///
    /// A root always has a node type, and its `dialect` field is the registry
    /// id, so this needs no attribute lookup.
    fn dialect(&self) -> Option<DialectId> {
        Some(DialectId::from_registry_id(
            self.node(self.root()).node_type.dialect,
        ))
    }

    fn language_attribute(&self) -> Option<LanguageTag> {
        self.node(self.root())
            .attribute("language")
            .and_then(|value| value.as_text())
            .map(|text| LanguageTag(text.to_string()))
    }

    /// The natural language, when the dialect's root declares one.
    ///
    /// Only natural-language dialects carry a `language` attribute; a Python
    /// root declares no natural language, since the dialect already says the
    /// text is Python.
    fn natural_language(&self) -> Option<LanguageTag> {
        if self.dialect() == Some(DialectId::CORE) {
            self.language_attribute()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageBearing;
    use crate::language::LanguageTag;
    use crate::tree::{AttributeValue, DialectId, NodeType, Tree, TreeBuilder};

    fn root_with(language: Option<&str>) -> Tree {
        let mut builder = TreeBuilder::new();
        let body = builder
            .push_leaf(NodeType::TOKEN, crate::Span::EMPTY, Vec::new())
            .expect("body");
        let attributes = language
            .map(|tag| {
                vec![(
                    "language".to_string(),
                    AttributeValue::Text(tag.to_string()),
                )]
            })
            .unwrap_or_default();
        let root = builder
            .push(NodeType::ROOT, crate::Span::EMPTY, attributes, &[body])
            .expect("root");
        builder.finish(root).expect("well formed")
    }

    #[test]
    fn a_core_root_reports_its_natural_language() {
        let tree = root_with(Some("zh"));
        assert_eq!(tree.dialect(), Some(DialectId::CORE));
        assert_eq!(tree.natural_language(), Some(LanguageTag("zh".to_string())));
    }

    #[test]
    fn a_root_without_a_language_attribute_has_none() {
        let tree = root_with(None);
        assert_eq!(tree.dialect(), Some(DialectId::CORE));
        assert_eq!(tree.natural_language(), None);
        assert_eq!(tree.language_attribute(), None);
    }
}
