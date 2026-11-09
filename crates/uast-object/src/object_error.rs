use std::fmt;

use uast_core::TreeError;
use uast_machine::MachineCodeError;

/// Why an object file could not be read.
#[derive(Debug)]
pub enum ObjectError {
    /// The bytes are not a file of a format this reader knows, or are malformed.
    Format(String),
    /// Decoding a section of code failed for a reason other than an instruction set
    /// no decoder reads (which leaves the section undecoded instead).
    Machine(MachineCodeError),
    /// The tree could not be built.
    Tree(TreeError),
}

impl fmt::Display for ObjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(message) => write!(f, "not a readable object file: {message}"),
            Self::Machine(error) => write!(f, "{error}"),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ObjectError {}

impl From<TreeError> for ObjectError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl From<MachineCodeError> for ObjectError {
    fn from(error: MachineCodeError) -> Self {
        Self::Machine(error)
    }
}

impl From<object::read::Error> for ObjectError {
    fn from(error: object::read::Error) -> Self {
        Self::Format(error.to_string())
    }
}
