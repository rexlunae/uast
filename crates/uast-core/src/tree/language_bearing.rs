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
    /// The dialect of the tree's first non-core node.
    ///
    /// The root is always core `NodeType::ROOT` (spec 0001 §5.2), so the
    /// root's own dialect cannot identify the grammar; a Rust or TypeScript
    /// tree would report core. The grammar shows up in the body's node
    /// types, so this scans in pre-order for the first node outside the core
    /// dialect. A tree built entirely from core types is core.
    fn dialect(&self) -> Option<DialectId> {
        self.pre_order_ids()
            .into_iter()
            .map(|id| DialectId::from_registry_id(self.node(id).node_type.dialect))
            .find(|dialect| !dialect.is_core())
            .or(Some(DialectId::CORE))
    }

    fn language_attribute(&self) -> Option<LanguageTag> {
        self.node(self.root())
            .attribute("language")
            .and_then(|value| value.as_text())
            .map(|text| LanguageTag(text.to_string()))
    }

    /// The natural language, when the root's `language` attribute names one.
    ///
    /// The attribute is overloaded: code trees declare their grammar there
    /// (`json`, `python`), which `check_root_body` relies on, while only the
    /// natural-language dialect declares a BCP 47 tag. Wrapping a grammar name
    /// in a `LanguageTag` would invent a language called "json", so the
    /// attribute is returned as a tag only when it is not a grammar name.
    fn natural_language(&self) -> Option<LanguageTag> {
        let tag = self.language_attribute()?;
        // Grammar names are dialect identities, not languages: wrapping "json"
        // in a `LanguageTag` would invent a human language called json.
        if DialectId::from_name(&tag.0).is_some_and(|d| d.is_grammar()) {
            return None;
        }
        Some(tag)
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageBearing;
    use crate::language::LanguageTag;
    use crate::tree::{AttributeValue, DialectId, NodeType, Tree, TreeBuilder};

    fn root_with(language: Option<&str>) -> Tree {
        let mut builder = TreeBuilder::new();
        // The body must satisfy `check_root_body`, which requires a Discourse
        // for `en` and a data value for `json`.
        let body_type = match language {
            Some("json") => NodeType::OBJECT,
            _ => NodeType::DISCOURSE,
        };
        let body = builder
            .push(body_type, crate::Span::EMPTY, Vec::new(), &[])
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
    fn a_grammar_name_is_not_a_natural_language() {
        // Devin review: the root `language` attribute holds grammar names for
        // code trees, and wrapping them in a LanguageTag invented a language
        // called "json".
        let tree = root_with(Some("json"));
        assert_eq!(tree.language_attribute().map(|t| t.0), Some("json".into()));
        assert_eq!(tree.natural_language(), None);
    }

    #[test]
    fn the_dialect_comes_from_the_body_not_the_core_root() {
        // Devin review: every valid root is core `NodeType::ROOT`, so reading
        // the root's dialect reported core for every tree.
        let mut builder = TreeBuilder::new();
        let dialect_type = NodeType::dialect(DialectId::RUST.registry_id(), 7);
        let body = builder
            .push(dialect_type, crate::Span::EMPTY, Vec::new(), &[])
            .expect("body");
        let root = builder
            .push(NodeType::ROOT, crate::Span::EMPTY, Vec::new(), &[body])
            .expect("root");
        let tree = builder.finish(root).expect("well formed");
        assert_eq!(tree.dialect(), Some(DialectId::RUST));
    }

    #[test]
    fn a_core_only_tree_reports_core() {
        assert_eq!(root_with(Some("en")).dialect(), Some(DialectId::CORE));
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
