//! Why a mesh could not be read.

use std::fmt;
use uast_core::TreeError;

use crate::GltfError;

/// Why a mesh could not be read. Offsets are bytes from the start of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeshError {
    /// The bytes are none of the formats this reader knows.
    Unrecognized,
    /// The file ended where `expected` was due.
    UnexpectedEnd { expected: &'static str },
    /// Something other than `expected` is at `offset`.
    Syntax {
        offset: usize,
        expected: &'static str,
    },
    /// The word at `offset` should be a number and is not one.
    Number { offset: usize },
    /// A face at `offset` names vertex `index`, which the file does not have.
    IndexOutOfRange { offset: usize, index: i64 },
    /// A binary file is shorter than its header says: `expected` bytes, of
    /// which only `actual` are there.
    Truncated { expected: u64, actual: u64 },
    /// The file declares `declared` items, more than the reader's limit.
    TooLarge { declared: u64, limit: u64 },
    /// A variant of the format this reader does not read.
    Unsupported { offset: usize, what: &'static str },
    /// A glTF asset could not be read.
    Gltf(GltfError),
    /// The tree could not be built.
    Tree(TreeError),
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unrecognized => f.write_str("not an STL, OBJ, PLY, OFF or glTF mesh"),
            Self::UnexpectedEnd { expected } => {
                write!(f, "the file ends where {expected} was expected")
            }
            Self::Syntax { offset, expected } => {
                write!(f, "expected {expected} at byte {offset}")
            }
            Self::Number { offset } => write!(f, "expected a number at byte {offset}"),
            Self::IndexOutOfRange { offset, index } => write!(
                f,
                "the face at byte {offset} names vertex {index}, which is not in the file"
            ),
            Self::Truncated { expected, actual } => write!(
                f,
                "the header promises {expected} bytes and the file has {actual}"
            ),
            Self::TooLarge { declared, limit } => write!(
                f,
                "the file declares {declared} items, more than the limit of {limit}"
            ),
            Self::Unsupported { offset, what } => {
                write!(f, "{what} at byte {offset} is not supported")
            }
            Self::Gltf(error) => write!(f, "{error}"),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for MeshError {}

impl From<GltfError> for MeshError {
    fn from(error: GltfError) -> Self {
        Self::Gltf(error)
    }
}

impl From<TreeError> for MeshError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
