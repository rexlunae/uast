//! The text encoding an SQLite database declares.

use serde::{Deserialize, Serialize};

/// The encoding of an SQLite database's text, from its header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SqliteTextEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

impl SqliteTextEncoding {
    /// The encoding a header code names: 1, 2 or 3.
    pub const fn of_code(code: u32) -> Option<Self> {
        match code {
            1 => Some(Self::Utf8),
            2 => Some(Self::Utf16Le),
            3 => Some(Self::Utf16Be),
            _ => None,
        }
    }
}
