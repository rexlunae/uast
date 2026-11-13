use sha2::{Digest, Sha256};
use std::fmt;

/// What a source file held when something was made from it: the SHA-256
/// of its bytes. A module compiled ahead of a run stands in for its file
/// only while the file still holds what it was compiled from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceDigest([u8; 32]);

impl SourceDigest {
    /// The digest of `source`, a file's bytes.
    pub fn of(source: &[u8]) -> Self {
        Self(Sha256::digest(source).into())
    }

    /// The digest whose bytes are `bytes`, as [`bytes`](Self::bytes) gave
    /// them when a file was compiled.
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub const fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for SourceDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}
