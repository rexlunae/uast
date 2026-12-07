/// An x86 instruction that carries the carry flag in: `adc` or `sbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum CarryOp {
    /// `adc`: `dst += src + carry`.
    AddWithCarry,
    /// `sbb`: `dst -= src + carry`.
    SubtractWithBorrow,
}

impl CarryOp {
    /// The instruction `mnemonic` (without a size suffix) names, or `None`.
    pub(super) fn from_mnemonic(mnemonic: &str) -> Option<Self> {
        Some(match mnemonic {
            "adc" => Self::AddWithCarry,
            "sbb" => Self::SubtractWithBorrow,
            _ => return None,
        })
    }
}
