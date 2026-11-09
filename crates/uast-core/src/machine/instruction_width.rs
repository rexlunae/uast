use serde::{Deserialize, Serialize};
use std::fmt;

/// How many bytes one instruction of an instruction set occupies.
///
/// A reader uses it to step through code it cannot decode and to check a decoder: an
/// AArch64 instruction is always four bytes, an x86 one anything from one to fifteen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstructionWidth {
    /// Every instruction is this many bytes.
    Fixed(u8),
    /// An instruction is between `min` and `max` bytes, inclusive.
    Variable {
        /// The shortest instruction.
        min: u8,
        /// The longest instruction.
        max: u8,
    },
}

impl InstructionWidth {
    /// The shortest instruction, in bytes.
    pub const fn min(self) -> u8 {
        match self {
            Self::Fixed(bytes) => bytes,
            Self::Variable { min, .. } => min,
        }
    }

    /// The longest instruction, in bytes.
    pub const fn max(self) -> u8 {
        match self {
            Self::Fixed(bytes) => bytes,
            Self::Variable { max, .. } => max,
        }
    }

    /// Whether an instruction of `bytes` bytes is a length this set can encode.
    pub const fn admits(self, bytes: usize) -> bool {
        bytes >= self.min() as usize && bytes <= self.max() as usize
    }
}

impl fmt::Display for InstructionWidth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed(bytes) => write!(f, "{bytes} bytes"),
            Self::Variable { min, max } => write!(f, "{min}–{max} bytes"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::InstructionWidth;

    #[test]
    fn widths_bound_what_they_admit() {
        let x86 = InstructionWidth::Variable { min: 1, max: 15 };
        assert!(x86.admits(1) && x86.admits(15) && !x86.admits(16) && !x86.admits(0));
        let aarch64 = InstructionWidth::Fixed(4);
        assert!(aarch64.admits(4) && !aarch64.admits(2));
        assert_eq!(aarch64.min(), aarch64.max());
    }
}
