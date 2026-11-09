use serde::{Deserialize, Serialize};
use std::fmt;

/// How many bytes one instruction of an instruction set occupies.
///
/// A reader uses it to step through code it cannot decode and to check a decoder: an
/// AArch64 instruction is always four bytes, an x86 one anything from one to fifteen, a
/// Thumb one two or four but never three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstructionWidth {
    /// Every instruction is this many bytes.
    Fixed(u8),
    /// An instruction is a whole number of `step`-byte units, at least `min` bytes and,
    /// when the instruction set bounds it, at most `max`. A WebAssembly `br_table` or a
    /// SPIR-V `OpSwitch` has no upper bound.
    Variable {
        /// The shortest instruction.
        min: u8,
        /// The longest instruction, or `None` when the length is unbounded. Wider than
        /// `min`, because some formats bound an instruction far past 255 bytes: SPIR-V's
        /// 16-bit word count allows 262 140.
        max: Option<u32>,
        /// The unit lengths grow in: 1 for x86, 2 for Thumb and RISC-V, 4 for SPIR-V.
        step: u8,
    },
    /// Instructions are packed into bundles of `bytes` bytes holding `slots` instructions
    /// each, whose bits do not fall on byte boundaries: an IA-64 bundle is 16 bytes and
    /// three 41-bit slots. A reader steps by bundle, never by instruction.
    Bundle {
        /// The bytes in one bundle.
        bytes: u8,
        /// The instructions in one bundle.
        slots: u8,
    },
}

impl InstructionWidth {
    /// The shortest unit a reader can step by, in bytes: an instruction, or a bundle.
    pub const fn min(self) -> u8 {
        match self {
            Self::Fixed(bytes) | Self::Bundle { bytes, .. } => bytes,
            Self::Variable { min, .. } => min,
        }
    }

    /// The longest unit, in bytes, or `None` when it is unbounded.
    pub const fn max(self) -> Option<u32> {
        match self {
            Self::Fixed(bytes) | Self::Bundle { bytes, .. } => Some(bytes as u32),
            Self::Variable { max, .. } => max,
        }
    }

    /// Whether a unit of `bytes` bytes is a length this set can encode.
    pub const fn admits(self, bytes: usize) -> bool {
        match self {
            Self::Fixed(width) | Self::Bundle { bytes: width, .. } => bytes == width as usize,
            Self::Variable { min, max, step } => {
                let bounded = match max {
                    Some(max) => bytes <= max as usize,
                    None => true,
                };
                // A zero step admits nothing rather than dividing by zero: the width
                // came from data, and a malformed one is refused, not a panic.
                step != 0 && bytes >= min as usize && bounded && bytes.is_multiple_of(step as usize)
            }
        }
    }
}

impl fmt::Display for InstructionWidth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed(bytes) => write!(f, "{bytes} bytes"),
            Self::Variable {
                min,
                max: Some(max),
                step: 1,
            } => write!(f, "{min}–{max} bytes"),
            Self::Variable {
                min,
                max: Some(max),
                step,
            } => write!(f, "{min}–{max} bytes in steps of {step}"),
            Self::Variable {
                min,
                max: None,
                step,
            } => write!(f, "at least {min} bytes in steps of {step}"),
            Self::Bundle { bytes, slots } => {
                write!(f, "{bytes}-byte bundles of {slots} instructions")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::InstructionWidth;

    #[test]
    fn widths_bound_what_they_admit() {
        let x86 = InstructionWidth::Variable {
            min: 1,
            max: Some(15),
            step: 1,
        };
        assert!(x86.admits(1) && x86.admits(15) && !x86.admits(16) && !x86.admits(0));
        let aarch64 = InstructionWidth::Fixed(4);
        assert!(aarch64.admits(4) && !aarch64.admits(2));
        assert_eq!(Some(u32::from(aarch64.min())), aarch64.max());
    }

    #[test]
    fn a_step_rules_out_the_lengths_between() {
        let thumb = InstructionWidth::Variable {
            min: 2,
            max: Some(4),
            step: 2,
        };
        assert!(thumb.admits(2) && thumb.admits(4) && !thumb.admits(3));
    }

    #[test]
    fn an_unbounded_width_admits_any_long_instruction() {
        let wasm = InstructionWidth::Variable {
            min: 1,
            max: None,
            step: 1,
        };
        assert!(wasm.admits(1) && wasm.admits(4096));
        assert_eq!(wasm.max(), None);
    }

    #[test]
    fn a_zero_step_admits_nothing() {
        let broken = InstructionWidth::Variable {
            min: 1,
            max: None,
            step: 0,
        };
        assert!(!broken.admits(4));
    }

    #[test]
    fn a_bundle_is_stepped_whole() {
        let ia64 = InstructionWidth::Bundle {
            bytes: 16,
            slots: 3,
        };
        assert!(ia64.admits(16) && !ia64.admits(5));
        assert_eq!(ia64.to_string(), "16-byte bundles of 3 instructions");
    }
}
