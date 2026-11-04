//! How much a reader is willing to allocate for one declared length.

use serde::{Deserialize, Serialize};

/// The bounds a reader applies to lengths a container declares.
///
/// Reading from a slice bounds a lying length for free: the bytes are not there,
/// so `take` fails. Reading from a stream has no such luck — a length of
/// `2^60` would be an allocation before anything noticed — so the bounds are
/// declared here instead, generously enough for every real file and finite
/// enough to refuse a hostile one.
///
/// The defaults leave room for what the checkpoints actually carry: the longest
/// metadata string is a chat template of a few kilobytes, and the largest array
/// is a vocabulary of a quarter of a million entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GgufLimits {
    /// The longest string, in bytes, a container may declare.
    pub max_string_bytes: u64,
    /// The most elements one array value may declare.
    pub max_array_elements: u64,
}

impl GgufLimits {
    /// Bounds for a caller that knows what it is reading.
    pub const fn new(max_string_bytes: u64, max_array_elements: u64) -> Self {
        Self {
            max_string_bytes,
            max_array_elements,
        }
    }
}

impl Default for GgufLimits {
    fn default() -> Self {
        // 64 MiB is four thousand chat templates, and 134 million elements is
        // five hundred vocabularies.
        Self {
            max_string_bytes: 1 << 26,
            max_array_elements: 1 << 27,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GgufLimits;

    #[test]
    fn the_defaults_admit_the_checkpoints_and_not_the_absurd() {
        let limits = GgufLimits::default();

        // A quarter-million-entry vocabulary fits, and so does a chat template.
        assert!(limits.max_array_elements > 248_320);
        assert!(limits.max_string_bytes > 1 << 20);

        // A terabyte does not.
        assert!(limits.max_string_bytes < 1 << 40);
        assert!(limits.max_array_elements < 1 << 40);
    }
}
