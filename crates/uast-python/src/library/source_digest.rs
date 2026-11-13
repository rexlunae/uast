use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;

/// What a source file held when something was made from it: the SHA-256
/// of its bytes. A module compiled ahead of a run stands in for its file
/// only while the file still holds what it was compiled from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

#[cfg(test)]
mod tests {
    use super::SourceDigest;

    #[test]
    fn a_digest_is_kept_and_read_back_as_it_was() {
        let digest = SourceDigest::of(b"print('kept')\n");
        let kept = serde_json::to_string(&digest).unwrap();
        let back: SourceDigest = serde_json::from_str(&kept).unwrap();
        assert_eq!(back, digest);
        assert_eq!(back.to_string(), digest.to_string());
        // Another file's is another digest.
        assert_ne!(back, SourceDigest::of(b"print('other')\n"));
    }
}
