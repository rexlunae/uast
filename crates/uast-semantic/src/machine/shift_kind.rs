/// How an operand modifier reshapes the register before it: Arm's shifts (`lsl #2`)
/// and extends (`sxtw`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShiftKind {
    ShiftLeft,
    LogicalShiftRight,
    ArithmeticShiftRight,
    RotateRight,
    /// Take the low `bits` and widen with zeros (`uxtw`).
    ZeroExtend(u16),
    /// Take the low `bits` and widen with the sign (`sxtw`).
    SignExtend(u16),
}

impl ShiftKind {
    /// The modifier spelled `text`, or `None`.
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        Some(match text.to_ascii_lowercase().as_str() {
            "lsl" => Self::ShiftLeft,
            "lsr" => Self::LogicalShiftRight,
            "asr" => Self::ArithmeticShiftRight,
            "ror" => Self::RotateRight,
            "uxtb" => Self::ZeroExtend(8),
            "uxth" => Self::ZeroExtend(16),
            "uxtw" => Self::ZeroExtend(32),
            "uxtx" => Self::ZeroExtend(64),
            "sxtb" => Self::SignExtend(8),
            "sxth" => Self::SignExtend(16),
            "sxtw" => Self::SignExtend(32),
            "sxtx" => Self::SignExtend(64),
            _ => return None,
        })
    }
}
