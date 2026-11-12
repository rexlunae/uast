use std::fmt;

/// The commit a compiler was built from, as much of it as is known.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Commit {
    /// The whole hash, as `rustc -vV` prints it.
    Full(String),
    /// Only the abbreviation `rustc --version` shows.
    Abbreviated(String),
}

impl Commit {
    /// The abbreviation `rustc --version` shows: nine characters of a
    /// full hash, or the abbreviation as it was read.
    pub fn short(&self) -> &str {
        match self {
            Commit::Full(hash) => hash.get(..9).unwrap_or(hash),
            Commit::Abbreviated(hash) => hash,
        }
    }

    /// The whole hash, when it is known.
    pub fn full(&self) -> Option<&str> {
        match self {
            Commit::Full(hash) => Some(hash),
            Commit::Abbreviated(_) => None,
        }
    }
}

impl fmt::Display for Commit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Commit::Full(hash) | Commit::Abbreviated(hash) => f.write_str(hash),
        }
    }
}
