/// An x86 two-operand arithmetic or logic instruction, `dst op= src`, and the
/// comparisons that set the flags without writing (`cmp`, `test`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Arithmetic {
    Add,
    Subtract,
    /// `cmp`: a subtraction that writes only the flags.
    Compare,
    And,
    /// `test`: an `and` that writes only the flags.
    Test,
    Or,
    Xor,
}

impl Arithmetic {
    /// The instruction `mnemonic` (Intel spelling, without a size suffix) names, or
    /// `None`.
    pub(super) fn from_mnemonic(mnemonic: &str) -> Option<Self> {
        Some(match mnemonic {
            "add" => Self::Add,
            "sub" => Self::Subtract,
            "cmp" => Self::Compare,
            "and" => Self::And,
            "test" => Self::Test,
            "or" => Self::Or,
            "xor" => Self::Xor,
            _ => return None,
        })
    }

    /// Whether the result is written to the destination, not only to the flags.
    pub(super) fn writes(self) -> bool {
        !matches!(self, Self::Compare | Self::Test)
    }
}
