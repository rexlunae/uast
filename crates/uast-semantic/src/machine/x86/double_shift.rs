/// An x86 double-precision shift: `shld` or `shrd`, filling from a second operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum DoubleShift {
    /// `shld`: shift left, filling from the source's high bits.
    Left,
    /// `shrd`: shift right, filling from the source's low bits.
    Right,
}

impl DoubleShift {
    /// The instruction `mnemonic` (without a size suffix) names, or `None`.
    pub(super) fn from_mnemonic(mnemonic: &str) -> Option<Self> {
        Some(match mnemonic {
            "shld" => Self::Left,
            "shrd" => Self::Right,
            _ => return None,
        })
    }
}
