use super::{Flag, RegisterRef, Value};
use serde::{Deserialize, Serialize};
use std::fmt;
use uast_core::ByteOrder;

/// Somewhere an instruction reads or writes: a register, a flag, or memory.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Location {
    Register(RegisterRef),
    Flag(Flag),
    /// `bytes` bytes of memory at `address`.
    ///
    /// `order` is the order those bytes hold the value in, stated only when there is
    /// more than one byte, since a single byte reads the same either way (spec 0001
    /// §4.4: byte order is recorded where it changes meaning). It is the program's
    /// order, so a big-endian MIPS load and a little-endian one differ here and
    /// nowhere else.
    Memory {
        address: Value,
        bytes: u16,
        order: Option<ByteOrder>,
    },
}

impl Location {
    /// `bytes` bytes of memory at `address`, in `order` when that matters.
    pub fn memory(address: Value, bytes: u16, order: ByteOrder) -> Self {
        Self::Memory {
            address,
            bytes,
            order: (bytes > 1).then_some(order),
        }
    }

    /// How many bits the location holds.
    pub fn bits(&self) -> u16 {
        match self {
            Self::Register(register) => register.bits,
            Self::Flag(_) => 1,
            Self::Memory { bytes, .. } => bytes * 8,
        }
    }
}

impl fmt::Display for Location {
    /// `rax:64`, `rax[8..16]`, `zero`, `m32le[address]` (`m8[address]` for a byte).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Register(register) => write!(f, "{register}"),
            Self::Flag(flag) => write!(f, "{flag}"),
            Self::Memory {
                address,
                bytes,
                order,
            } => {
                let order = match order {
                    Some(ByteOrder::Little) => "le",
                    Some(ByteOrder::Big) => "be",
                    None => "",
                };
                write!(f, "m{}{order}[{address}]", bytes * 8)
            }
        }
    }
}
