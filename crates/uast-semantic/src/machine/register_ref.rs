use serde::{Deserialize, Serialize};
use std::fmt;

/// A run of bits in one register: the whole of `rax`, or `eax` as bits 0..32 of `rax`,
/// or `ah` as bits 8..16 of it.
///
/// `name` is the register's canonical name as the instruction set's register file
/// spells it (an open set across instruction sets, so text), always naming the whole
/// register; a narrower name is a slice of it. Writing a slice changes only its bits,
/// unless the instruction set widens the write (x86-64's 32-bit registers, AArch64's
/// `w` registers), which a lifter states by writing the whole register instead.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegisterRef {
    /// The whole register.
    pub name: String,
    /// The lowest bit of the slice.
    pub offset: u16,
    /// How many bits the slice holds.
    pub bits: u16,
}

impl RegisterRef {
    /// The whole of register `name`, `bits` wide.
    pub fn whole(name: impl Into<String>, bits: u16) -> Self {
        Self {
            name: name.into(),
            offset: 0,
            bits,
        }
    }

    /// Bits `offset..offset + bits` of register `name`.
    pub fn slice(name: impl Into<String>, offset: u16, bits: u16) -> Self {
        Self {
            name: name.into(),
            offset,
            bits,
        }
    }
}

impl fmt::Display for RegisterRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.offset == 0 {
            write!(f, "{}:{}", self.name, self.bits)
        } else {
            write!(
                f,
                "{}[{}..{}]",
                self.name,
                self.offset,
                self.offset + self.bits
            )
        }
    }
}
