/// An x86 shift or rotate of one operand: `shl` (and its alias `sal`), `shr`, `sar`,
/// `rol`, `ror`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Shift {
    Left,
    LogicalRight,
    ArithmeticRight,
    RotateLeft,
    RotateRight,
}

impl Shift {
    /// The instruction `mnemonic` (without a size suffix) names, or `None`.
    pub(super) fn from_mnemonic(mnemonic: &str) -> Option<Self> {
        Some(match mnemonic {
            "shl" | "sal" => Self::Left,
            "shr" => Self::LogicalRight,
            "sar" => Self::ArithmeticRight,
            "rol" => Self::RotateLeft,
            "ror" => Self::RotateRight,
            _ => return None,
        })
    }
}
