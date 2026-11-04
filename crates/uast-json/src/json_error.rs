//! What can go wrong while reading JSON.

use std::fmt;

use uast_core::TreeError;

/// A JSON document that cannot be read into a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonError {
    /// The document ends in the middle of a value.
    UnexpectedEnd,
    /// A byte is not one a value may start with.
    UnexpectedByte { offset: usize, byte: u8 },
    /// A string literal holds a raw control character.
    ControlInString { offset: usize },
    /// An escape sequence is not one JSON defines, or its hex digits are not.
    InvalidEscape { offset: usize },
    /// A number literal does not follow the grammar.
    InvalidNumber { offset: usize },
    /// A container holds a trailing comma.
    TrailingComma { offset: usize },
    /// The document holds more than one top-level value.
    TrailingContent { offset: usize },
    /// Containers nest deeper than this reader follows.
    DepthLimit { depth: usize },
    /// The spine refused the tree the document describes.
    Tree(TreeError),
}

impl From<TreeError> for JsonError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEnd => f.write_str("the document ends inside a value"),
            Self::UnexpectedByte { offset, byte } => {
                write!(f, "byte {byte:#04x} at {offset} does not start a value")
            }
            Self::ControlInString { offset } => {
                write!(f, "a string at {offset} holds a raw control character")
            }
            Self::InvalidEscape { offset } => {
                write!(
                    f,
                    "a string at {offset} holds an escape JSON does not define"
                )
            }
            Self::InvalidNumber { offset } => write!(f, "a number at {offset} is not one"),
            Self::TrailingComma { offset } => {
                write!(f, "a container at {offset} has a trailing comma")
            }
            Self::TrailingContent { offset } => {
                write!(f, "the document continues at {offset} after its value")
            }
            Self::DepthLimit { depth } => {
                write!(f, "containers nest deeper than {depth} levels")
            }
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for JsonError {}

#[cfg(test)]
mod tests {
    use super::JsonError;

    #[test]
    fn every_error_says_what_went_wrong() {
        for error in [
            JsonError::UnexpectedEnd,
            JsonError::UnexpectedByte {
                offset: 3,
                byte: b'x',
            },
            JsonError::ControlInString { offset: 1 },
            JsonError::InvalidEscape { offset: 1 },
            JsonError::InvalidNumber { offset: 0 },
            JsonError::TrailingComma { offset: 5 },
            JsonError::TrailingContent { offset: 9 },
            JsonError::DepthLimit { depth: 128 },
        ] {
            assert!(!error.to_string().is_empty(), "{error:?}");
        }
    }
}
