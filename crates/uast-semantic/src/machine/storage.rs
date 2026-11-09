use super::Flag;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Something data flow tracks the definitions of: a whole register, a flag, or a
/// stack slot.
///
/// A stack slot is named by its offset in bytes from the stack pointer's value on
/// entry to the function, so it is the same slot however the stack pointer or a frame
/// pointer reaches it. Other memory is not tracked.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Storage {
    /// A whole register, by the lifter's name for it.
    Register(String),
    Flag(Flag),
    /// The stack slot at this offset from the entry stack pointer.
    Stack(i64),
}

impl fmt::Display for Storage {
    /// `rax`, `zero`, `stack[-8]`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Register(name) => f.write_str(name),
            Self::Flag(flag) => write!(f, "{flag}"),
            Self::Stack(offset) => write!(f, "stack[{offset}]"),
        }
    }
}
