use std::fmt;

/// Text that is not a decimal numeral this type can hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDecimalError(pub(crate) String);

impl fmt::Display for ParseDecimalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} is not a decimal numeral", self.0)
    }
}

impl std::error::Error for ParseDecimalError {}
