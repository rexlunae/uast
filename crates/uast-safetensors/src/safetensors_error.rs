//! What can go wrong while reading a safetensors container.

use std::fmt;

use uast_core::TreeError;

/// A safetensors file that cannot be read into a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SafetensorsError {
    /// The file ends before the header it declares does.
    Truncated,
    /// The header is not JSON of the shape the format defines.
    Header { message: String },
    /// The header is not UTF-8.
    NotUtf8,
    /// A tensor's byte range runs past the payload.
    OutOfBounds {
        name: String,
        end: u64,
        payload: u64,
    },
    /// A tensor's byte range ends before it begins.
    ReversedRange { name: String },
    /// Two descriptors name the same tensor.
    DuplicateName { name: String },
    /// Two tensors claim the same bytes.
    Overlap { name: String, begin: u64, end: u64 },
    /// No tensor claims these payload bytes.
    Gap { begin: u64, end: u64 },
    /// A declared length is beyond what this reader will allocate for it.
    Oversized {
        what: &'static str,
        declared: u64,
        limit: u64,
    },
    /// The stream failed for a reason that is not its end.
    Io { message: String },
    /// A number in the header does not fit a tree attribute.
    Unrepresentable(u64),
    /// An index names one tensor twice, so which shard holds it cannot be answered.
    DuplicateIndexEntry { name: String },
    /// The index is not a document of the shape the format defines.
    Index { message: String },
    /// A set was given no shards, and a checkpoint is at least one file.
    EmptySet,
    /// Two shards of a set have the same file name, so the index cannot say which
    /// one it means.
    DuplicateShard { name: String },
    /// Two shards declare a tensor of the same name.
    DuplicateTensor { name: String },
    /// The index names a shard the set does not hold.
    MissingShard { name: String, shard: String },
    /// The index says a shard holds a tensor the shard does not declare.
    TensorNotInShard { name: String, shard: String },
    /// The spine refused the tree the container describes.
    Tree(TreeError),
}

impl fmt::Display for SafetensorsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("the file ends before the header does"),
            Self::Header { message } => {
                write!(f, "the header is not a safetensors header: {message}")
            }
            Self::NotUtf8 => f.write_str("the header is not UTF-8"),
            Self::OutOfBounds { name, end, payload } => write!(
                f,
                "tensor {name} ends at {end}, past the {payload}-byte payload"
            ),
            Self::ReversedRange { name } => write!(f, "tensor {name} ends before it begins"),
            Self::DuplicateName { name } => write!(f, "two descriptors name the tensor {name}"),
            Self::Overlap { name, begin, end } => write!(
                f,
                "tensor {name} claims bytes {begin}.., which are inside {end}"
            ),
            Self::Gap { begin, end } => {
                write!(f, "no tensor claims the payload bytes {begin}..{end}")
            }
            Self::Oversized {
                what,
                declared,
                limit,
            } => write!(f, "a {what} of {declared} bytes is beyond {limit}"),
            Self::Io { message } => write!(f, "the stream failed: {message}"),
            Self::DuplicateIndexEntry { name } => {
                write!(f, "the index names the tensor {name} twice")
            }
            Self::Index { message } => write!(f, "the index is not an index: {message}"),
            Self::EmptySet => f.write_str("a set of no shards is not a checkpoint"),
            Self::DuplicateShard { name } => {
                write!(f, "two shards of the set are named {name}")
            }
            Self::DuplicateTensor { name } => {
                write!(f, "two shards of the set declare the tensor {name}")
            }
            Self::MissingShard { name, shard } => write!(
                f,
                "the index puts {name} in {shard}, which the set does not hold"
            ),
            Self::TensorNotInShard { name, shard } => write!(
                f,
                "the index puts {name} in {shard}, which does not declare it"
            ),
            Self::Unrepresentable(value) => write!(f, "{value} does not fit a tree attribute"),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for SafetensorsError {}

#[cfg(test)]
mod tests {
    use super::SafetensorsError;

    #[test]
    fn every_error_says_what_went_wrong() {
        for error in [
            SafetensorsError::Truncated,
            SafetensorsError::Header {
                message: "missing shape".to_string(),
            },
            SafetensorsError::NotUtf8,
            SafetensorsError::OutOfBounds {
                name: "w".to_string(),
                end: 9,
                payload: 8,
            },
            SafetensorsError::ReversedRange {
                name: "w".to_string(),
            },
            SafetensorsError::Unrepresentable(u64::MAX),
        ] {
            assert!(!error.to_string().is_empty(), "{error:?}");
        }
    }
}
