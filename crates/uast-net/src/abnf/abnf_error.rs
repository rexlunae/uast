use std::fmt;
use uast_core::TreeError;

/// Why a rule list could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbnfError {
    /// A byte that does not belong where it stands.
    UnexpectedByte { offset: usize, byte: u8 },
    /// The text ended inside a rule.
    UnexpectedEnd,
    /// A numeric value that is empty or does not fit 32 bits.
    InvalidNumber { offset: usize },
    /// A repetition whose maximum is below its minimum.
    InvalidRepeat { offset: usize },
    /// No rule and no line: RFC 5234's `rulelist` needs one or more.
    Empty,
    /// The tree could not be built.
    Tree(TreeError),
}

impl fmt::Display for AbnfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedByte { offset, byte } => {
                write!(f, "unexpected byte {byte:#04x} at offset {offset}")
            }
            Self::UnexpectedEnd => write!(f, "the rule list ends inside a rule"),
            Self::InvalidNumber { offset } => write!(f, "an invalid number at offset {offset}"),
            Self::InvalidRepeat { offset } => {
                write!(
                    f,
                    "a repetition whose maximum is below its minimum at offset {offset}"
                )
            }
            Self::Empty => write!(f, "the rule list holds no rule or line"),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for AbnfError {}

impl From<TreeError> for AbnfError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}
