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

    /// The body's grammar, when this is a code or data tree.
    fn grammar(&self) -> Option<DialectId> {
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
    /// The grammar this tree is written in, from its root's `language`
    /// attribute.
    ///
    /// The attribute is the spec's grammar identity (PR-1): it names the type
    /// the body must have, and `check_root_body` enforces that. It is
    /// therefore authoritative, unlike the node types beneath it: a JSON body
    /// is built from *core* `Object`/`Array` node types, so scanning for a
    /// non-core node cannot recover the JSON dialect, while a core body may
    /// also embed a node from another dialect without changing what the tree
    /// is overall (Devin review caught both).
    ///
    /// A natural-language root names a language rather than a grammar, so it
    /// reports the core dialect: the structural rules are the same for every
    /// natural language.
    fn dialect(&self) -> Option<DialectId> {
        let Some(tag) = self.language_attribute() else {
            return Some(DialectId::CORE);
        };
        // Only an exact grammar name counts. File-extension aliases such as
        // `ts` (TypeScript) and `py` collide with BCP 47 tags (`ts` is also
        // Tsonga), so they are deliberately not accepted from an attribute.
        DialectId::from_grammar_name(&tag.0).or(Some(DialectId::CORE))
    }

    /// The root's `language` attribute, as written.
    ///
    /// This is the raw text boundary: it may hold a grammar name or a BCP 47
    /// tag. Use [`grammar`](LanguageBearing::grammar) or
    /// [`natural_language`](LanguageBearing::natural_language) to interpret it.
    fn language_attribute(&self) -> Option<LanguageTag> {
        self.node(self.root())
            .attribute("language")
            .and_then(|value| value.as_text())
            .map(|text| LanguageTag(text.to_string()))
    }

    /// The body's grammar, when the tree is a code or data tree.
    ///
    /// Distinguishes a JSON tree from an English one without guessing: a
    /// grammar name in the attribute names a grammar, anything else names a
    /// natural language.
    fn grammar(&self) -> Option<DialectId> {
        let tag = self.language_attribute()?;
        DialectId::from_grammar_name(&tag.0)
    }

    /// The natural language, when the root's attribute names one.
    ///
    /// A grammar name is a dialect identity, not a language, so a JSON tree
    /// reports no natural language rather than inventing one called "json".
    /// Every other value is taken as a BCP 47 tag, which is why the check is
    /// against exact grammar names and never against file-extension aliases.
    fn natural_language(&self) -> Option<LanguageTag> {
        let tag = self.language_attribute()?;
        if DialectId::from_grammar_name(&tag.0).is_some() {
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
    fn the_grammar_comes_from_the_attribute_not_nested_nodes() {
        // Devin review: a JSON body is built from core Object/Array types, so
        // scanning for a non-core node reported core for every JSON tree.
        assert_eq!(root_with(Some("json")).dialect(), Some(DialectId::JSON));
        assert_eq!(root_with(Some("json")).grammar(), Some(DialectId::JSON));
    }

    #[test]
    fn an_embedded_foreign_node_does_not_change_the_tree_dialect() {
        // Devin review: scanning pre-order let the first foreign descendant
        // override the whole tree, so an English discourse embedding one Rust
        // node reported Rust.
        let mut builder = TreeBuilder::new();
        let embedded = builder
            .push(
                NodeType::dialect(DialectId::RUST.registry_id(), 7),
                crate::Span::EMPTY,
                Vec::new(),
                &[],
            )
            .expect("embedded");
        let discourse = builder
            .push(
                NodeType::DISCOURSE,
                crate::Span::EMPTY,
                Vec::new(),
                &[embedded],
            )
            .expect("body");
        let root = builder
            .push(
                NodeType::ROOT,
                crate::Span::EMPTY,
                vec![(
                    "language".to_string(),
                    AttributeValue::Text("en".to_string()),
                )],
                &[discourse],
            )
            .expect("root");
        let tree = builder.finish(root).expect("well formed");
        assert_eq!(tree.dialect(), Some(DialectId::CORE));
        assert_eq!(tree.grammar(), None, "English is not a grammar");
        assert_eq!(tree.natural_language(), Some(LanguageTag("en".to_string())));
    }

    #[test]
    fn a_bcp47_tag_that_looks_like_a_file_extension_stays_a_language() {
        // Devin review: `ts` is both TypeScript's extension and Tsonga's
        // BCP 47 tag. An attribute holds names, not extensions, so a Tsonga
        // passage must not become a TypeScript tree.
        let tree = root_with(Some("ts"));
        assert_eq!(tree.natural_language(), Some(LanguageTag("ts".to_string())));
        assert_eq!(tree.grammar(), None);
        assert_eq!(tree.dialect(), Some(DialectId::CORE));
    }

    #[test]
    fn a_core_root_reports_its_natural_language() {
        let tree = root_with(Some("zh"));
        assert_eq!(tree.dialect(), Some(DialectId::CORE));
        assert_eq!(tree.grammar(), None);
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
