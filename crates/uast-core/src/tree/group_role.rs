use std::fmt;

use serde::{Deserialize, Serialize};

use super::{BinaryOperator, UnaryOperator};

/// The `role` attribute of a `Group` (spec 0001 §5.2).
///
/// The role is a free tag: a dialect may declare its own (a tree-sitter
/// dialect uses the grammar's node kind). Part of it is the spine's own
/// closed vocabulary, which every consumer reads the same way: the operator
/// groups `binop:OP` and `unop:OP`, and `paren`. [`GroupRole::parse`] reads
/// those into their variants and keeps every other tag, verbatim, as
/// [`GroupRole::Other`].
///
/// Reading accepts a few historical spellings (`binop:&&`, `binop:||`,
/// `unop:!`, and `parenthesized` or the grammars' `parenthesized_expression`
/// for `paren`); writing, through [`Display`](fmt::Display), always uses the
/// canonical one. A dialect tag such as `parenthesized_expression` is written
/// as the dialect gave it, with [`group`](crate::group), so the text in a tree
/// never changes by passing through this type.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GroupRole {
    /// A binary operator expression: two operands.
    Binary(BinaryOperator),
    /// A unary operator expression: one operand.
    Unary(UnaryOperator),
    /// A parenthesized expression: one operand.
    Paren,
    /// A role outside the spine's vocabulary, as written.
    Other(String),
}

impl GroupRole {
    /// The prefix of a binary operator role.
    pub const BINARY_PREFIX: &'static str = "binop:";
    /// The prefix of a unary operator role.
    pub const UNARY_PREFIX: &'static str = "unop:";
    /// The canonical spelling of [`GroupRole::Paren`].
    pub const PAREN: &'static str = "paren";

    /// Reads a role attribute's text.
    pub fn parse(s: &str) -> Self {
        if let Some(op) = s
            .strip_prefix(Self::BINARY_PREFIX)
            .and_then(BinaryOperator::parse)
        {
            return Self::Binary(op);
        }
        if let Some(op) = s
            .strip_prefix(Self::UNARY_PREFIX)
            .and_then(UnaryOperator::parse)
        {
            return Self::Unary(op);
        }
        match s {
            Self::PAREN | "parenthesized" | "parenthesized_expression" => Self::Paren,
            _ => Self::Other(s.to_string()),
        }
    }
}

impl fmt::Display for GroupRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Binary(op) => write!(f, "{}{op}", Self::BINARY_PREFIX),
            Self::Unary(op) => write!(f, "{}{op}", Self::UNARY_PREFIX),
            Self::Paren => f.write_str(Self::PAREN),
            Self::Other(tag) => f.write_str(tag),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BinaryOperator, GroupRole, UnaryOperator};

    #[test]
    fn operator_roles_round_trip() {
        for op in BinaryOperator::ALL {
            let role = GroupRole::Binary(op);
            assert_eq!(GroupRole::parse(&role.to_string()), role);
        }
        for op in UnaryOperator::ALL {
            let role = GroupRole::Unary(op);
            assert_eq!(GroupRole::parse(&role.to_string()), role);
        }
        assert_eq!(GroupRole::parse("paren"), GroupRole::Paren);
        assert_eq!(GroupRole::Paren.to_string(), "paren");
        assert_eq!(GroupRole::parse("binop:+").to_string(), "binop:+");
        assert_eq!(GroupRole::parse("binop:not in").to_string(), "binop:not in");
    }

    #[test]
    fn historical_spellings_are_read() {
        assert_eq!(
            GroupRole::parse("binop:&&"),
            GroupRole::Binary(BinaryOperator::And)
        );
        assert_eq!(
            GroupRole::parse("binop:||"),
            GroupRole::Binary(BinaryOperator::Or)
        );
        assert_eq!(
            GroupRole::parse("unop:!"),
            GroupRole::Unary(UnaryOperator::Not)
        );
        assert_eq!(GroupRole::parse("parenthesized"), GroupRole::Paren);
        assert_eq!(
            GroupRole::parse("parenthesized_expression"),
            GroupRole::Paren
        );
    }

    #[test]
    fn other_tags_are_kept_verbatim() {
        for tag in ["lambda", "function_declaration", "binop:<>", "unop:", ""] {
            let role = GroupRole::parse(tag);
            assert_eq!(role, GroupRole::Other(tag.to_string()));
            assert_eq!(role.to_string(), tag);
        }
    }
}
