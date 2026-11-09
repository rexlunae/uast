use std::fmt;

/// Text that is not a fraction `n` or `n/d` of `i128`s with a nonzero `d`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseRationalError(pub(crate) String);

impl fmt::Display for ParseRationalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} is not a fraction of 128-bit integers", self.0)
    }
}

impl std::error::Error for ParseRationalError {}
