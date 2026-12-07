//! The roles of an SQL text's tree.

use crate::role::Role;

/// What a node of an SQL text's tree is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SqlRole {
    /// The statements of the text, as a run of tokens.
    Statements,
}

impl Role for SqlRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::Statements => "statements",
        }
    }
}
