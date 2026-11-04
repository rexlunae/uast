use std::fmt;

use uast_core::TreeError;

/// What went wrong reading a GGUF container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GgufError {
    /// The file does not open with the GGUF magic.
    NotGguf,
    /// The file ends before the structure it declares does.
    Truncated,
    /// The version is one this reader does not know.
    UnsupportedVersion(u32),
    /// A value names a type this reader does not know.
    UnknownValueType(u32),
    /// An array names an array as its element type, which recursion would follow
    /// without a bound. The element type of a GGUF array is a scalar.
    NestedArray,
    /// A string in the container is not UTF-8.
    NotUtf8,
    /// A count in the container does not fit the tree's identifiers.
    Unrepresentable(u64),
    /// A declared length is beyond what this reader will allocate for it.
    Oversized {
        what: &'static str,
        declared: u64,
        limit: u64,
    },
    /// A metadata key appears twice.
    ///
    /// The format gives each key one place in the table, and a reader that keeps
    /// both cannot say which value the file meant.
    DuplicateKey { key: String },
    /// The source failed for a reason that is not its end.
    Io { message: String },
    /// The spine refused the tree the container describes.
    Tree(TreeError),
}

impl fmt::Display for GgufError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotGguf => f.write_str("the file does not open with the GGUF magic"),
            Self::Truncated => f.write_str("the file ends before the container does"),
            Self::UnsupportedVersion(version) => write!(f, "unsupported GGUF version {version}"),
            Self::UnknownValueType(kind) => write!(f, "unknown GGUF value type {kind}"),
            Self::NestedArray => f.write_str("an array cannot hold an array"),
            Self::NotUtf8 => f.write_str("a string in the container is not UTF-8"),
            Self::Unrepresentable(value) => write!(f, "{value} does not fit a tree attribute"),
            Self::Oversized {
                what,
                declared,
                limit,
            } => write!(f, "a {what} of {declared} bytes is beyond {limit}"),
            Self::DuplicateKey { key } => write!(f, "the metadata key {key} appears twice"),
            Self::Io { message } => write!(f, "the source failed: {message}"),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for GgufError {}

impl From<TreeError> for GgufError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
