//! The roles of a regular expression's tree.

use crate::role::Role;

/// What a node of a regular expression's tree is: one per kind of regex
/// syntax node, and the pattern around them when it has delimiters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RegexRole {
    /// The whole pattern, when its syntax does not cover the text.
    Pattern,
    Empty,
    Flags,
    Literal,
    Dot,
    Assertion,
    UnicodeClass,
    PerlClass,
    BracketedClass,
    Repetition,
    Group,
    Alternation,
    Concatenation,
}

impl Role for RegexRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pattern => "pattern",
            Self::Empty => "empty",
            Self::Flags => "flags",
            Self::Literal => "literal",
            Self::Dot => "dot",
            Self::Assertion => "assertion",
            Self::UnicodeClass => "unicode_class",
            Self::PerlClass => "perl_class",
            Self::BracketedClass => "bracketed_class",
            Self::Repetition => "repetition",
            Self::Group => "group",
            Self::Alternation => "alternation",
            Self::Concatenation => "concatenation",
        }
    }
}
