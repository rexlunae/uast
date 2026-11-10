//! Why a glTF asset could not be read.

use std::fmt;
use uast_core::TreeError;
use uast_json::JsonError;

/// Why a glTF asset could not be read. Offsets are bytes from the start of
/// the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GltfError {
    /// The bytes are neither a GLB file nor a JSON object.
    NotGltf,
    /// The JSON is not UTF-8 from the byte at `offset`.
    Utf8 { offset: u64 },
    /// The JSON starting at byte `base` of the file does not parse; the
    /// error's own offsets count from `base`.
    Json { base: u64, error: JsonError },
    /// A GLB file is shorter than its header or a chunk says.
    Truncated { expected: u64, actual: u64 },
    /// The value at `offset` is not the `expected` JSON shape.
    Shape { offset: u64, expected: &'static str },
    /// A version or variant this reader does not read.
    Unsupported { offset: u64, what: &'static str },
    /// The asset declares more elements than the reader's limit.
    TooLarge { declared: u64, limit: u64 },
    /// The tree could not be built.
    Tree(TreeError),
}

impl fmt::Display for GltfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotGltf => f.write_str("not a glTF document or GLB file"),
            Self::Utf8 { offset } => write!(f, "the JSON is not UTF-8 at byte {offset}"),
            Self::Json { base, error } => {
                write!(
                    f,
                    "the JSON starting at byte {base} does not parse: {error}"
                )
            }
            Self::Truncated { expected, actual } => {
                write!(f, "the file should have {expected} bytes and has {actual}")
            }
            Self::Shape { offset, expected } => write!(f, "expected {expected} at byte {offset}"),
            Self::Unsupported { offset, what } => {
                write!(f, "{what} at byte {offset} is not supported")
            }
            Self::TooLarge { declared, limit } => write!(
                f,
                "the asset declares {declared} elements, more than the limit of {limit}"
            ),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for GltfError {}

impl From<TreeError> for GltfError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
