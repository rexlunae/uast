use crate::{DecodeFailure, Encoding};
use serde::{Deserialize, Serialize};

/// A byte sequence that could not be decoded under its declared encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodeError {
    pub encoding: Encoding,
    /// Byte offset into the original byte sequence at which decoding failed.
    pub offset: usize,
    pub failure: DecodeFailure,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} decoding failed: {} at byte offset {}",
            self.encoding, self.failure, self.offset
        )
    }
}

impl std::error::Error for DecodeError {}

#[cfg(test)]
mod tests {
    use super::DecodeError;
    use crate::{DecodeFailure, Encoding};

    #[test]
    fn display_names_the_encoding_offset_and_failure() {
        let error = DecodeError {
            encoding: Encoding::Utf16BigEndian,
            offset: 7,
            failure: DecodeFailure::UnpairedSurrogate,
        };

        assert_eq!(
            error.to_string(),
            "UTF-16 big-endian decoding failed: unpaired surrogate at byte offset 7"
        );
    }
}
