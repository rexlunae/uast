use serde::{Deserialize, Serialize};
use std::fmt;

/// Why a lifted function cannot become a semantic [`Function`](crate::Function) (plan
/// step L5b). Each names the instruction or block, an index into the lifted program's
/// instructions or the graph's blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TranslationError {
    /// The lifter does not know what the instruction does.
    Opaque { instruction: usize },
    /// The instruction calls or jumps through an address computed when it runs.
    Unresolved { instruction: usize },
    /// The instruction uses the address of a symbol, a relocation, or its own
    /// address, which the semantic program has no memory layout to give.
    Address { instruction: usize },
    /// The instruction jumps into another function, past its entry.
    Shared { instruction: usize },
    /// The instruction enters the operating system or a debugger.
    Trap { instruction: usize },
    /// A register wider than 128 bits, or rotated at a width that is no power of two.
    Width { instruction: usize },
}

impl fmt::Display for TranslationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Opaque { instruction } => {
                write!(f, "instruction {instruction} has no known meaning")
            }
            Self::Unresolved { instruction } => {
                write!(
                    f,
                    "instruction {instruction} transfers to a computed address"
                )
            }
            Self::Address { instruction } => {
                write!(
                    f,
                    "instruction {instruction} uses an address the program has no layout for"
                )
            }
            Self::Shared { instruction } => {
                write!(
                    f,
                    "instruction {instruction} jumps into the middle of another function"
                )
            }
            Self::Trap { instruction } => write!(f, "instruction {instruction} traps"),
            Self::Width { instruction } => {
                write!(
                    f,
                    "instruction {instruction} uses a width the translation cannot express"
                )
            }
        }
    }
}

impl std::error::Error for TranslationError {}
