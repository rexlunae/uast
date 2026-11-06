//! What can go wrong while reading a disk image.

use std::fmt;

use uast_core::TreeError;

/// A disk image or partition table that cannot be read into a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskError {
    /// The image ends before the structure it declares does.
    Truncated,
    /// The bytes do not open with the signature the format requires.
    BadMagic {
        expected: &'static str,
        found: [u8; 4],
    },
    /// A structure names an offset or a length outside the image.
    OutOfBounds {
        what: &'static str,
        offset: u64,
        length: u64,
    },
    /// A declared count is beyond what this reader will allocate for it.
    Oversized {
        what: &'static str,
        declared: u64,
        limit: u64,
    },
    /// A field holds a value the format does not define.
    Unknown { what: &'static str, value: u64 },
    /// The image does not hold a part the format requires.
    Missing { what: &'static str },
    /// The image is written in a layout this reader does not interpret.
    ///
    /// A format that can say "this file needs a reader that knows feature X" is
    /// telling the truth; guessing at the layout would report offsets that are
    /// wrong rather than missing.
    Unsupported { what: &'static str },
    /// A pair of redundant fields disagree, which the format says they cannot.
    Disagreement {
        what: &'static str,
        first: u64,
        second: u64,
    },
    /// A compressed structure that does not decompress.
    Undecodable { what: &'static str },
    /// The stream failed for a reason that is not its end.
    Io { message: String },
    /// The spine refused the tree the image describes.
    Tree(TreeError),
}

impl fmt::Display for DiskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("the image ends before the structure does"),
            Self::BadMagic { expected, found } => {
                write!(f, "expected the signature {expected}, found {:02x?}", found)
            }
            Self::OutOfBounds {
                what,
                offset,
                length,
            } => write!(
                f,
                "a {what} at {offset} of {length} bytes runs past the image"
            ),
            Self::Oversized {
                what,
                declared,
                limit,
            } => write!(f, "a {what} of {declared} is beyond {limit}"),
            Self::Unknown { what, value } => {
                write!(f, "a {what} of {value} is not one the format defines")
            }
            Self::Missing { what } => write!(f, "the image holds no {what}"),
            Self::Unsupported { what } => write!(f, "a {what} this reader does not interpret"),
            Self::Disagreement {
                what,
                first,
                second,
            } => write!(f, "the two {what} disagree: {first} and {second}"),
            Self::Undecodable { what } => write!(f, "a {what} that does not decompress"),
            Self::Io { message } => write!(f, "the stream failed: {message}"),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for DiskError {}

impl From<TreeError> for DiskError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

#[cfg(test)]
mod tests {
    use super::DiskError;

    #[test]
    fn every_error_says_what_went_wrong() {
        for error in [
            DiskError::Truncated,
            DiskError::BadMagic {
                expected: "EFI PART",
                found: *b"nope",
            },
            DiskError::OutOfBounds {
                what: "table",
                offset: 4096,
                length: 8192,
            },
            DiskError::Oversized {
                what: "entry array",
                declared: 1 << 40,
                limit: 1 << 20,
            },
            DiskError::Unknown {
                what: "volume descriptor",
                value: 9,
            },
            DiskError::Disagreement {
                what: "copies of a length",
                first: 1,
                second: 2,
            },
            DiskError::Undecodable {
                what: "metadata block",
            },
            DiskError::Io {
                message: "gone".to_string(),
            },
        ] {
            assert!(!error.to_string().is_empty(), "{error:?}");
        }
    }
}
