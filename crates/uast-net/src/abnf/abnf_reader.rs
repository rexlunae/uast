use super::emitter::Emitter;
use super::parser::Parser;
use super::{AbnfDocument, AbnfError, AbnfIssue};
use uast_core::{AttributeKey, AttributeValue, Grammar, NodeType, SourceLanguage, Span};

/// Reads an ABNF rule list (RFC 5234 and RFC 7405) into a tree.
///
/// Each rule's references point, as a `rule` node reference, at the name
/// that defines the rule; a reference to a core rule of RFC 5234's
/// Appendix B that the list does not define says `core`, and one to a rule
/// nobody defines says `undefined` and is an issue. A rule defined twice
/// with `=`, or added to with `=/` before it is defined, is an issue too.
/// Rule names are case-insensitive.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AbnfReader;

impl AbnfReader {
    /// Reads `source`.
    pub fn read(source: &str) -> Result<AbnfDocument, AbnfError> {
        let mut parser = Parser::new(source);
        let rules = parser.rules()?;
        let mut emitter = Emitter::new();
        let module = emitter.module(&rules, &parser.comments, source.len())?;
        let language: Grammar = "abnf".parse().expect("listed");
        let root = emitter.builder.push(
            NodeType::ROOT,
            Span::new(0, source.len() as u64).unwrap_or(Span::EMPTY),
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text(SourceLanguage::Grammar(language).to_string()),
            )],
            &[module],
        )?;
        let tree = emitter.builder.finish(root)?;
        // Definitions are checked before references, so put the issues
        // back in the order they stand in.
        let mut issues = emitter.issues;
        issues.sort_by_key(AbnfIssue::offset);
        Ok(AbnfDocument { tree, issues })
    }
}
