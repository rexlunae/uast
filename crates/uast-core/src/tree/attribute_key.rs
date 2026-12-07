use std::fmt;

use serde::{Deserialize, Serialize};

use super::AttributeValue;

/// The attribute keys the core vocabulary defines (spec 0001 §4.3, §4.4,
/// §5.2, §8.2, §9) and the keys `uast-core` itself reads on core and math
/// nodes.
///
/// A node stores its keys as text, because the set is open: a dialect adds
/// its own keys (a mesh's `vertex_count`, a disk's `volume_id`). Code names a
/// core key through this type and a dialect key through its own type or a
/// `&str`; both reach a node through [`AttributeName`]. The spelling exists
/// only in [`as_str`](Self::as_str), so trees, the wire format and printed
/// output keep the exact key text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttributeKey {
    /// `language`: what a subtree is written in (§4.3).
    Language,
    /// `byte_order`: the order a subtree's multi-byte values are stored in
    /// (§4.4).
    ByteOrder,
    /// `title` of a `Discourse`.
    Title,
    /// `level` of a `Heading`.
    Level,
    /// `kind`: the closed vocabulary of `Token`, `Literal`, `Loop`,
    /// `Parameter`, `Import`, `Clause`, `Phrase`, `Quotation` and `Emphasis`.
    Kind,
    /// `relation` of a `DiscourseMarker`.
    Relation,
    /// `ordered` of a `List`.
    Ordered,
    /// `marker` of a `ListItem`.
    Marker,
    /// `term` of a `Definition`.
    Term,
    /// `form` of a `Discourse` root: `Prose` or `Verse`.
    Form,
    /// `value` of a `Boolean`.
    Value,
    /// `name` of a `FunctionDef`, `ClassDef` or `Parameter`.
    Name,
    /// `async` of a `FunctionDef`.
    Async,
    /// `default` of a `Parameter`.
    Default,
    /// `identifier` of a `Name`.
    Identifier,
    /// `module` of an `Import`.
    Module,
    /// `names` of an `Import`.
    Names,
    /// `keyword` of an `Argument`.
    Keyword,
    /// `role`: a `Group`'s operator or tag, a dialect's role tag on a
    /// `Token`, and the part a term plays in a machine `Memory` reference.
    Role,
    /// `effects` of a `Stream` (§8.2).
    Effects,
    /// `effect` of a `Barrier` (§8.2).
    Effect,
    /// `expect` of a `Hole` (§9).
    Expect,
    /// `message` of an `Error`: what went wrong.
    Message,
    /// `position` of a math `Script` or `UnderOver`: which rule it follows.
    Position,
    /// `syntax_kind`: the grammar's own name for the node, kept by syntax
    /// bridges for round-tripping (§7.4).
    SyntaxKind,
    /// `syntax_field`: the grammar field the node fills in its parent.
    SyntaxField,
    /// `syntax_named`: whether the grammar names the node.
    SyntaxNamed,
    /// `type`: a type hint on a `Parameter`.
    Type,
    /// `returns`: a return type hint on a `FunctionDef`.
    Returns,
    /// `text`: a node's spelling when the tree has no source text for it.
    Text,
}

impl AttributeKey {
    /// Every core key, in the order of this declaration.
    pub const ALL: [Self; 30] = [
        Self::Language,
        Self::ByteOrder,
        Self::Title,
        Self::Level,
        Self::Kind,
        Self::Relation,
        Self::Ordered,
        Self::Marker,
        Self::Term,
        Self::Form,
        Self::Value,
        Self::Name,
        Self::Async,
        Self::Default,
        Self::Identifier,
        Self::Module,
        Self::Names,
        Self::Keyword,
        Self::Role,
        Self::Effects,
        Self::Effect,
        Self::Expect,
        Self::Message,
        Self::Position,
        Self::SyntaxKind,
        Self::SyntaxField,
        Self::SyntaxNamed,
        Self::Type,
        Self::Returns,
        Self::Text,
    ];

    /// The key as it is written in a tree.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::ByteOrder => "byte_order",
            Self::Title => "title",
            Self::Level => "level",
            Self::Kind => "kind",
            Self::Relation => "relation",
            Self::Ordered => "ordered",
            Self::Marker => "marker",
            Self::Term => "term",
            Self::Form => "form",
            Self::Value => "value",
            Self::Name => "name",
            Self::Async => "async",
            Self::Default => "default",
            Self::Identifier => "identifier",
            Self::Module => "module",
            Self::Names => "names",
            Self::Keyword => "keyword",
            Self::Role => "role",
            Self::Effects => "effects",
            Self::Effect => "effect",
            Self::Expect => "expect",
            Self::Message => "message",
            Self::Position => "position",
            Self::SyntaxKind => "syntax_kind",
            Self::SyntaxField => "syntax_field",
            Self::SyntaxNamed => "syntax_named",
            Self::Type => "type",
            Self::Returns => "returns",
            Self::Text => "text",
        }
    }

    /// The core key spelled `key`, or `None` for a dialect's own key.
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == key)
    }

    /// This key paired with `value`, as a node's attribute list holds it.
    pub fn with(self, value: AttributeValue) -> (String, AttributeValue) {
        (self.as_str().to_owned(), value)
    }

    /// This key paired with a text value.
    pub fn text(self, value: impl Into<String>) -> (String, AttributeValue) {
        self.with(AttributeValue::Text(value.into()))
    }

    /// This key paired with a boolean value.
    pub fn flag(self, value: bool) -> (String, AttributeValue) {
        self.with(AttributeValue::Flag(value))
    }
}

impl fmt::Display for AttributeKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<AttributeKey> for String {
    fn from(key: AttributeKey) -> Self {
        key.as_str().to_owned()
    }
}

impl PartialEq<str> for AttributeKey {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<AttributeKey> for str {
    fn eq(&self, other: &AttributeKey) -> bool {
        self == other.as_str()
    }
}

impl PartialEq<AttributeKey> for String {
    fn eq(&self, other: &AttributeKey) -> bool {
        self == other.as_str()
    }
}

impl PartialEq<AttributeKey> for &str {
    fn eq(&self, other: &AttributeKey) -> bool {
        *self == other.as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::{AttributeKey, AttributeValue};

    #[test]
    fn keys_round_trip_through_their_spelling() {
        for key in AttributeKey::ALL {
            assert_eq!(AttributeKey::parse(key.as_str()), Some(key));
            assert_eq!(key.to_string(), key.as_str());
        }
        assert_eq!(AttributeKey::parse("message"), Some(AttributeKey::Message));
        assert_eq!(AttributeKey::parse("vertex_count"), None);
        assert_eq!(AttributeKey::parse("Kind"), None);
    }

    #[test]
    fn spellings_are_distinct() {
        for (i, a) in AttributeKey::ALL.iter().enumerate() {
            for b in &AttributeKey::ALL[i + 1..] {
                assert_ne!(a.as_str(), b.as_str());
            }
        }
    }

    #[test]
    fn pairs_carry_the_spelling() {
        assert_eq!(
            AttributeKey::SyntaxKind.text("call"),
            (
                "syntax_kind".to_string(),
                AttributeValue::Text("call".to_string())
            )
        );
        assert_eq!(
            AttributeKey::Async.flag(true),
            ("async".to_string(), AttributeValue::Flag(true))
        );
    }

    #[test]
    fn stored_keys_compare_with_core_keys() {
        let stored = String::from("kind");
        assert!(stored == AttributeKey::Kind);
        assert!(*stored.as_str() == AttributeKey::Kind);
        assert!("kind" == AttributeKey::Kind);
        assert!(AttributeKey::Kind == *"kind");
        assert!(stored != AttributeKey::Role);
    }
}
