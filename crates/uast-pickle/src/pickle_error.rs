use uast_core::TreeError;

/// Why a pickle could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickleError {
    /// The bytes ended inside an opcode, or before `STOP`.
    Truncated { offset: usize },
    /// A byte that is no opcode.
    UnknownOpcode { offset: usize, byte: u8 },
    /// An opcode took more from the stack than there was.
    StackUnderflow { offset: usize },
    /// An opcode closing a mark found none.
    NoMark { offset: usize },
    /// A memo key read before it was stored.
    MemoMissing { offset: usize, key: u64 },
    /// An operand that is not what its opcode says it is.
    Malformed { offset: usize, what: &'static str },
    /// An opcode applied to a value it cannot apply to (`BUILD` on a list).
    Unsupported { offset: usize, what: &'static str },
    /// A protocol number past the highest.
    Protocol { number: i64 },
    /// A tree that is not a pickle tree, or a node in it of the wrong shape.
    Shape { what: String },
    /// A node the asked protocol cannot write.
    NeedsProtocol { what: &'static str, protocol: u8 },
    /// A cycle through values that only exist once their parts do (a
    /// tuple holding itself), which no opcodes can build.
    Cycle,
    /// The tree builder refused the tree.
    Tree(TreeError),
}

impl From<TreeError> for PickleError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl std::fmt::Display for PickleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { offset } => write!(f, "pickle data was truncated at byte {offset}"),
            Self::UnknownOpcode { offset, byte } => {
                write!(f, "invalid load key, '\\x{byte:02x}' at byte {offset}")
            }
            Self::StackUnderflow { offset } => {
                write!(f, "unpickling stack underflow at byte {offset}")
            }
            Self::NoMark { offset } => write!(f, "could not find MARK at byte {offset}"),
            Self::MemoMissing { key, .. } => write!(f, "Memo value not found at index {key}"),
            Self::Malformed { offset, what } => write!(f, "{what} at byte {offset}"),
            Self::Unsupported { offset, what } => write!(f, "{what} at byte {offset}"),
            Self::Protocol { number } => {
                write!(f, "pickle protocol must be <= 5, not {number}")
            }
            Self::Shape { what } => write!(f, "not a pickle tree: {what}"),
            Self::NeedsProtocol { what, protocol } => {
                write!(f, "{what} cannot be written in protocol {protocol}")
            }
            Self::Cycle => f.write_str("a value holds itself through values made from their parts"),
            Self::Tree(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for PickleError {}
