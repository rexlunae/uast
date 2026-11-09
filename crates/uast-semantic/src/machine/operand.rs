use super::{MemoryOperand, ShiftKind};
use uast_core::NodeId;

/// One operand as the lifter reads it from an `Operand` node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Operand {
    /// A register, by the name the register file gives it.
    Register(String),
    /// A register list (`{r4, lr}`).
    Registers(Vec<String>),
    Immediate(i64),
    Memory(MemoryOperand),
    /// A label or symbol, by its `Address` node, and its text (which is also how a
    /// condition-code operand, Arm's `eq` in `csel x0, x1, x2, eq`, is read).
    Symbol(NodeId, String),
    /// A relocation expression (`%lo(sym)`, `:lo12:sym`), by its `Address` node.
    Relocation(NodeId),
    /// AT&T's `*%rax`: the text after the `*`.
    Indirect(String),
    /// A shift or extend applied to the operand before it (`lsl #2`, `sxtw`).
    Shift(ShiftKind, Option<i64>),
    /// A shift by a register (Arm's `lsl r1`).
    ShiftByRegister(ShiftKind, String),
    /// Anything else (a floating-point constant, an expression).
    Other,
}

impl Operand {
    /// The register this operand names, if it is one.
    pub(crate) fn as_register(&self) -> Option<&str> {
        match self {
            Self::Register(name) => Some(name),
            _ => None,
        }
    }
}
