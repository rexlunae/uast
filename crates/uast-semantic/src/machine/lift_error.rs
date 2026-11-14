use serde::{Deserialize, Serialize};
use std::fmt;
use uast_core::NodeId;

/// Why a tree could not be lifted: it is not a well-formed machine-code tree.
///
/// An instruction the lifter does not know is never an error; it is lifted as an
/// [`OpaqueEffect`](super::OpaqueEffect).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LiftError {
    /// A `Program` node has no `isa` attribute naming a registered instruction set.
    MissingIsa { program: NodeId },
    /// A `Program` node's `byte_order` attribute does not name a byte order.
    InvalidByteOrder { program: NodeId },
    /// A `Program` or `Instruction` node's `syntax` attribute names no assembly syntax.
    InvalidSyntax { node: NodeId },
}

impl fmt::Display for LiftError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingIsa { program } => {
                write!(f, "program {program:?} names no registered instruction set")
            }
            Self::InvalidByteOrder { program } => {
                write!(f, "program {program:?} states an invalid byte order")
            }
            Self::InvalidSyntax { node } => {
                write!(f, "node {node:?} names no assembly syntax")
            }
        }
    }
}

impl std::error::Error for LiftError {}
