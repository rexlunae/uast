use uast_semantic::ValueType;

/// How the machine lowering finds a variable of the program it lowers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Variable {
    /// It holds its value. A record or array holds the address of its own
    /// block of memory, which is the value's bytes.
    Value(ValueType),
    /// It lives in memory, as a scalar whose address is taken or a global
    /// does: the name holds the address, and reading or writing it goes
    /// through memory.
    Cell(ValueType),
}

impl Variable {
    pub(crate) fn value_type(self) -> ValueType {
        match self {
            Self::Value(ty) | Self::Cell(ty) => ty,
        }
    }
}
