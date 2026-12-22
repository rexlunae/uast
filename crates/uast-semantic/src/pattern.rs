use crate::Literal;
use serde::{Deserialize, Serialize};

/// A pattern tested against the scrutinee of a [`Statement::Match`](crate::Statement::Match).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pattern {
    /// Matches any value without binding (`_`).
    Wildcard,
    /// Matches any value and binds it to `name` in the arm's scope.
    Binding(String),
    /// Matches a value equal to this literal.
    Literal(Literal),
    /// Matches an ordered scalar value within `start..end` or `start..=end`.
    Range {
        start: Literal,
        end: Literal,
        inclusive: bool,
    },
    /// Matches a variant of an [`Enum`](crate::TypeDefinition::Enum) and
    /// destructures its named fields.
    Variant {
        variant: String,
        #[serde(default)]
        bindings: Vec<(String, Pattern)>,
    },
    /// Matches `Some(inner)` of an [`Optional`](crate::TypeDefinition::Optional).
    Some(Box<Pattern>),
    /// Matches `None` of an [`Optional`](crate::TypeDefinition::Optional).
    None,
    /// Matches a [`Tuple`](crate::TypeDefinition::Tuple) element by element.
    Tuple(Vec<Pattern>),
    /// Matches if any of the sub-patterns matches (`p1 | p2`).
    Or(Vec<Pattern>),
}
