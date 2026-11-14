use crate::Key;
use std::hash::{Hash, Hasher};

/// A key as it is hashed and compared, seen without making a [`Key`]: a
/// member name looked up by its text needs no string of its own.
pub(crate) enum KeyRef<'a> {
    Str(&'a str),
    /// Any key that is not a string.
    Other(&'a Key),
}

/// A string key hashes as its text, so that its text finds it.
impl Hash for KeyRef<'_> {
    fn hash<H: Hasher>(&self, h: &mut H) {
        match self {
            KeyRef::Str(s) => s.hash(h),
            KeyRef::Other(key) => key.hash(h),
        }
    }
}

impl PartialEq for KeyRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (KeyRef::Str(a), KeyRef::Str(b)) => a == b,
            (KeyRef::Other(a), KeyRef::Other(b)) => a == b,
            _ => false,
        }
    }
}
