//! What can go wrong reading a tokenizer's configuration.

use std::fmt;

use uast_core::TreeError;

/// What went wrong reading a `tokenizer.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenizerError {
    /// The document is not JSON of the shape the format defines.
    Document { message: String },
    /// The document says its model is one this reader does not know.
    ///
    /// An unknown algorithm decides how every token is produced, so it is refused rather than
    /// carried as a name nothing can act on.
    UnknownModel { name: String },
    /// The vocabulary holds two tokens at one id.
    DuplicateId { id: u32 },
    /// A vocabulary entry is not a token the format can address.
    Vocabulary { message: String },
    /// A pipeline stage this reader cannot follow.
    Pipeline { message: String },
    /// A count does not fit a tree attribute.
    Unrepresentable(u64),
    /// The source failed for a reason that is not its end.
    Io { message: String },
    /// The spine refused the tree the document describes.
    Tree(TreeError),
}

impl fmt::Display for TokenizerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document { message } => write!(f, "the document is not a tokenizer: {message}"),
            Self::UnknownModel { name } => {
                write!(
                    f,
                    "the tokenizer names the model {name}, which this reader does not know"
                )
            }
            Self::DuplicateId { id } => write!(f, "two tokens are numbered {id}"),
            Self::Pipeline { message } => {
                write!(f, "a pipeline stage cannot be read: {message}")
            }
            Self::Vocabulary { message } => {
                write!(f, "the vocabulary is not a vocabulary: {message}")
            }
            Self::Unrepresentable(value) => write!(f, "{value} does not fit a tree attribute"),
            Self::Io { message } => write!(f, "the source failed: {message}"),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for TokenizerError {}

impl From<TreeError> for TokenizerError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerError;

    #[test]
    fn every_error_says_what_went_wrong() {
        for error in [
            TokenizerError::Document {
                message: "missing field `model`".to_string(),
            },
            TokenizerError::UnknownModel {
                name: "WordPieceV2".to_string(),
            },
            TokenizerError::DuplicateId { id: 7 },
            TokenizerError::Vocabulary {
                message: "a token is not a string".to_string(),
            },
            TokenizerError::Pipeline {
                message: "a stage names no type".to_string(),
            },
            TokenizerError::Unrepresentable(u64::MAX),
            TokenizerError::Io {
                message: "gone".to_string(),
            },
        ] {
            assert!(!error.to_string().is_empty(), "{error:?}");
        }
    }
}
