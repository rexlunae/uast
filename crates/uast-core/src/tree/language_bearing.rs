//! Typed source identity shared by tree-shaped values.
use crate::tree::{DialectId, Node, Tree};
use crate::{LanguageError, LanguageTag, SourceLanguage};

pub trait LanguageBearing {
    fn source_language(&self) -> Result<Option<SourceLanguage>, LanguageError>;

    fn dialect(&self) -> Result<Option<DialectId>, LanguageError> {
        Ok(Some(self.grammar()?.unwrap_or(DialectId::CORE)))
    }

    fn grammar(&self) -> Result<Option<DialectId>, LanguageError> {
        Ok(self
            .source_language()?
            .and_then(|language| language.grammar()))
    }

    fn natural_language(&self) -> Result<Option<LanguageTag>, LanguageError> {
        Ok(self.source_language()?.and_then(|language| match language {
            SourceLanguage::Natural(tag) => Some(tag),
            SourceLanguage::Rust
            | SourceLanguage::TypeScript
            | SourceLanguage::JavaScript
            | SourceLanguage::Json
            | SourceLanguage::Python
            | SourceLanguage::Yaml
            | SourceLanguage::Tsx
            | SourceLanguage::Java
            | SourceLanguage::Ada
            | SourceLanguage::Chat
            | SourceLanguage::Gguf => None,
        }))
    }
}

impl LanguageBearing for Node {
    fn source_language(&self) -> Result<Option<SourceLanguage>, LanguageError> {
        SourceLanguage::from_attributes(&self.attributes)
    }
}

impl LanguageBearing for Tree {
    fn source_language(&self) -> Result<Option<SourceLanguage>, LanguageError> {
        self.node(self.root()).source_language()
    }

    /// The grammar of a tree: the root's language when it names one, and
    /// otherwise the dialect the body carries.
    ///
    /// A text tree says what its language is in `Root.language` and the dialects
    /// agree with it. A binary container cannot: it is not text, the attribute
    /// is a language tag, and the file has no language to tag, so its root says
    /// `und` and the body's `(dialect, type)` pair is the identity. Falling back
    /// to the body is what keeps `tree.dialect()` answering `gguf` for a GGUF
    /// checkpoint and `safetensors` for a safetensors one.
    fn grammar(&self) -> Result<Option<DialectId>, LanguageError> {
        if let Some(dialect) = self
            .source_language()?
            .and_then(|language| language.grammar())
        {
            return Ok(Some(dialect));
        }

        Ok(self
            .body()
            .map(|body| self.node(body).node_type.dialect)
            .filter(|dialect| dialect.is_grammar()))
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
        assert_eq!(
            tree.source_language()
                .unwrap()
                .map(|language| language.to_string()),
            Some("json".into())
        );
        assert_eq!(tree.natural_language().unwrap(), None);
    }

    #[test]
    fn the_grammar_comes_from_the_attribute_not_nested_nodes() {
        // Devin review: a JSON body is built from core Object/Array types, so
        // scanning for a non-core node reported core for every JSON tree.
        assert_eq!(
            root_with(Some("json")).dialect().unwrap(),
            Some(DialectId::JSON)
        );
        assert_eq!(
            root_with(Some("json")).grammar().unwrap(),
            Some(DialectId::JSON)
        );
    }

    #[test]
    fn an_embedded_foreign_node_does_not_change_the_tree_dialect() {
        // Devin review: scanning pre-order let the first foreign descendant
        // override the whole tree, so an English discourse embedding one Rust
        // node reported Rust.
        let mut builder = TreeBuilder::new();
        let embedded = builder
            .push(
                NodeType::dialect(DialectId::RUST, 7),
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
        assert_eq!(tree.dialect().unwrap(), Some(DialectId::CORE));
        assert_eq!(tree.grammar().unwrap(), None, "English is not a grammar");
        assert_eq!(
            tree.natural_language().unwrap(),
            Some("en".parse::<LanguageTag>().expect("valid language tag"))
        );
    }

    #[test]
    fn a_bcp47_tag_that_looks_like_a_file_extension_stays_a_language() {
        // Devin review: `ts` is both TypeScript's extension and Tsonga's
        // BCP 47 tag. An attribute holds names, not extensions, so a Tsonga
        // passage must not become a TypeScript tree.
        let tree = root_with(Some("ts"));
        assert_eq!(
            tree.natural_language().unwrap(),
            Some("ts".parse::<LanguageTag>().expect("valid language tag"))
        );
        assert_eq!(tree.grammar().unwrap(), None);
        assert_eq!(tree.dialect().unwrap(), Some(DialectId::CORE));
    }

    #[test]
    fn a_core_root_reports_its_natural_language() {
        let tree = root_with(Some("zh"));
        assert_eq!(tree.dialect().unwrap(), Some(DialectId::CORE));
        assert_eq!(tree.grammar().unwrap(), None);
        assert_eq!(
            tree.natural_language().unwrap(),
            Some("zh".parse::<LanguageTag>().expect("valid language tag"))
        );
    }

    #[test]
    fn a_root_without_a_language_attribute_has_none() {
        let tree = root_with(None);
        assert_eq!(tree.dialect().unwrap(), Some(DialectId::CORE));
        assert_eq!(tree.natural_language().unwrap(), None);
        assert_eq!(tree.source_language().unwrap(), None);
    }

    #[test]
    fn an_explicit_undetermined_root_allows_a_generic_body() {
        for language in [None, Some("und")] {
            let mut builder = TreeBuilder::new();
            let body = builder
                .push(NodeType::GROUP, crate::Span::EMPTY, Vec::new(), &[])
                .unwrap();
            let attributes = language
                .map(|tag| vec![("language".into(), AttributeValue::Text(tag.into()))])
                .unwrap_or_default();
            let root = builder
                .push(NodeType::ROOT, crate::Span::EMPTY, attributes, &[body])
                .unwrap();
            builder
                .finish(root)
                .expect("undetermined roots do not impose discourse shape");
        }
    }

    #[test]
    fn a_tree_without_a_language_takes_its_dialect_from_the_body() {
        let mut builder = TreeBuilder::new();
        let body = builder
            .push(
                NodeType::dialect(DialectId::GGUF, 0x01),
                crate::Span::EMPTY,
                Vec::new(),
                &[],
            )
            .expect("a dialect body");
        let root = builder
            .push(NodeType::ROOT, crate::Span::EMPTY, Vec::new(), &[body])
            .expect("a root");
        let tree = builder.finish(root).expect("the tree assembles");

        // A container has no language to name, so the root names none and the
        // body's dialect is what the tree is.
        assert_eq!(tree.source_language().expect("a language"), None);
        assert_eq!(tree.natural_language().expect("no language"), None);
        assert_eq!(tree.grammar().expect("a grammar"), Some(DialectId::GGUF));
        assert_eq!(tree.dialect().expect("a dialect"), Some(DialectId::GGUF));
    }

    #[test]
    fn a_core_body_leaves_the_tree_core() {
        let mut builder = TreeBuilder::new();
        let body = builder
            .push(NodeType::DISCOURSE, crate::Span::EMPTY, Vec::new(), &[])
            .expect("a discourse body");
        let root = builder
            .push(NodeType::ROOT, crate::Span::EMPTY, Vec::new(), &[body])
            .expect("a root");
        let tree = builder.finish(root).expect("the tree assembles");

        assert_eq!(tree.grammar().expect("no grammar"), None);
        assert_eq!(tree.dialect().expect("a dialect"), Some(DialectId::CORE));
    }
}
