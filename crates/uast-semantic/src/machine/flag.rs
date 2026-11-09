use serde::{Deserialize, Serialize};
use std::fmt;

/// A one-bit condition flag that arithmetic sets and branches test.
///
/// These are the four flags x86 (`ZF`, `SF`, `CF`, `OF`) and Arm (`Z`, `N`, `C`, `V`)
/// share. Their meanings differ in one place, which the transfers that set them state
/// rather than this type: after a subtraction, x86's carry is the borrow and Arm's is
/// its inverse. Instruction sets without flags (RISC-V, MIPS) compare into registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Flag {
    /// The result was zero.
    Zero,
    /// The result's top bit was set (x86 `SF`, Arm `N`).
    Sign,
    /// An unsigned carry out, or the borrow (x86) or its inverse (Arm) on subtraction.
    Carry,
    /// Signed overflow.
    Overflow,
}

impl Flag {
    /// The spelling used in messages.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::Sign => "sign",
            Self::Carry => "carry",
            Self::Overflow => "overflow",
        }
    }
}

impl fmt::Display for Flag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
