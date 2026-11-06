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
    /// More than one file was given, and one of them does not say which part of a
    /// checkpoint it is.
    UnsplitSet { files: usize },
    /// Two files of a set declare different lengths for it.
    ConflictingSplit { first: u32, second: u32 },
    /// Two files of a set declare the same number.
    DuplicateSplit { number: u32 },
    /// A set is missing files: the numbers it does not hold.
    IncompleteSplit { missing: Vec<u32> },
    /// The tensor count over the sequence is not what one file declared for it.
    TensorCountMismatch { declared: u32, counted: u64 },
    /// A file of a set is numbered outside the range the set declares.
    ExtraSplit { number: u32, count: u32 },
    /// Two files of a set declare different tensor counts for it.
    ConflictingTensorCount { first: u32, second: u32 },
    /// Two files of a set declare a tensor of the same name, so which one a name
    /// means cannot be answered.
    DuplicateTensor { name: String },
    /// A set was given no files, and a checkpoint is at least one file.
    EmptySet,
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
            Self::UnsplitSet { files } => write!(
                f,
                "{files} files were given, and not all of them declare a split"
            ),
            Self::ConflictingSplit { first, second } => {
                write!(f, "the set is declared as {first} files and as {second}")
            }
            Self::DuplicateSplit { number } => {
                write!(f, "two files declare they are number {number}")
            }
            Self::IncompleteSplit { missing } => {
                write!(f, "the set is missing files {missing:?}")
            }
            Self::TensorCountMismatch { declared, counted } => {
                write!(f, "the set declares {declared} tensors and holds {counted}")
            }
            Self::ExtraSplit { number, count } => write!(
                f,
                "a file declares it is number {number} of a set of {count}"
            ),
            Self::ConflictingTensorCount { first, second } => {
                write!(f, "the set is declared as {first} tensors and as {second}")
            }
            Self::DuplicateTensor { name } => {
                write!(f, "two files of the set declare the tensor {name}")
            }
            Self::EmptySet => f.write_str("a set of no files is not a checkpoint"),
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
