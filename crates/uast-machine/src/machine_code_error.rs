use std::fmt;
use uast_asm::AsmError;
use uast_core::{InstructionSet, Processor, TreeError};

/// Why machine code could not be read into a tree.
///
/// Bytes that do not decode are not an error: they become `Data` nodes and the read goes
/// on. What remains is an instruction set no decoder here reads, a decoder that would
/// not start, and a tree the builder refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MachineCodeError {
    /// No decoder here reads this instruction set in this byte order.
    Unsupported(InstructionSet),
    /// The processor a reader is on does not execute the reader's instruction set.
    ForeignProcessor(Processor, InstructionSet),
    /// The decoder refused to start or to decode.
    Decoder(String),
    /// The text a decoder printed could not be built into the tree.
    Assembly(AsmError),
    /// The tree builder refused the tree.
    Tree(TreeError),
}

impl fmt::Display for MachineCodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(isa) => write!(f, "no decoder reads {isa} machine code"),
            Self::ForeignProcessor(processor, isa) => {
                write!(f, "{processor} does not execute {isa} machine code")
            }
            Self::Decoder(message) => write!(f, "the decoder failed: {message}"),
            Self::Assembly(error) => write!(f, "{error}"),
            Self::Tree(error) => write!(f, "the machine-code tree is malformed: {error}"),
        }
    }
}

impl std::error::Error for MachineCodeError {}

impl From<AsmError> for MachineCodeError {
    fn from(error: AsmError) -> Self {
        Self::Assembly(error)
    }
}

impl From<TreeError> for MachineCodeError {
    fn from(error: TreeError) -> Self {
        Self::Tree(error)
    }
}

impl From<capstone::Error> for MachineCodeError {
    fn from(error: capstone::Error) -> Self {
        Self::Decoder(error.to_string())
    }
}
