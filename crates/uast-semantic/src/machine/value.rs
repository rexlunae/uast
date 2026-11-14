use super::{BitOp, Comparison, Flag, LaneOp, Location, RegisterRef, UnaryBitOp};
use serde::{Deserialize, Serialize};
use std::fmt;
use uast_core::NodeId;

/// A fixed-width bit-vector computed from the machine state before an instruction.
///
/// Every value has a width in bits ([`Value::bits`]); the operands of a binary
/// operation or comparison have the same width, and widths change only through
/// [`ZeroExtend`](Self::ZeroExtend), [`SignExtend`](Self::SignExtend) and
/// [`Truncate`](Self::Truncate). A comparison gives one bit, which is what guards and
/// flags hold.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Value {
    /// A constant, its bits in the low `bits` of `value`.
    Constant {
        value: u64,
        bits: u16,
    },
    /// What a location holds.
    Read(Box<Location>),
    Binary {
        op: BitOp,
        left: Box<Value>,
        right: Box<Value>,
    },
    Unary {
        op: UnaryBitOp,
        operand: Box<Value>,
    },
    Compare {
        op: Comparison,
        left: Box<Value>,
        right: Box<Value>,
    },
    /// `op` applied to each of the `lanes` equal lanes of `left` (lane 0 in its
    /// lowest bits) and of `right`, giving a value as wide as `left`. For a shift,
    /// `right` is one amount, as wide as a lane and below its width, that every
    /// lane is shifted by; otherwise it is as wide as `left`.
    Lanes {
        op: LaneOp,
        lanes: u16,
        left: Box<Value>,
        right: Box<Value>,
    },
    /// `value` widened to `bits` with zeros.
    ZeroExtend {
        value: Box<Value>,
        bits: u16,
    },
    /// `value` widened to `bits` with copies of its top bit.
    SignExtend {
        value: Box<Value>,
        bits: u16,
    },
    /// The low `bits` of `value`.
    Truncate {
        value: Box<Value>,
        bits: u16,
    },
    /// `then` when the one-bit `condition` is set, else `otherwise`.
    Select {
        condition: Box<Value>,
        then: Box<Value>,
        otherwise: Box<Value>,
    },
    /// The address an `Address` node names (a label or symbol in assembly text).
    Symbol {
        node: NodeId,
        bits: u16,
    },
    /// A constant the linker computes from the relocation expression an `Address` node
    /// holds (`%hi(sym)`, `%lo(sym)`, `:lo12:sym`): part of an address, not one. A
    /// high part a `lui` loads is the address less the low part its `%lo` adds, in
    /// place, so the two add up to the address at any width.
    Relocation {
        node: NodeId,
        bits: u16,
    },
    /// The address of the instruction being lifted.
    InstructionAddress {
        bits: u16,
    },
    /// The address of the instruction after it, which a call saves as its return
    /// address and x86's `rip` reads as.
    NextAddress {
        bits: u16,
    },
    /// Bits the instruction set leaves undefined (x86's carry after a multi-bit shift).
    Undefined {
        bits: u16,
    },
}

impl Value {
    /// The constant `value`, cut to `bits`.
    pub fn constant(value: i64, bits: u16) -> Self {
        let mask = if bits >= 64 {
            u64::MAX
        } else {
            (1u64 << bits) - 1
        };
        Self::Constant {
            value: value as u64 & mask,
            bits,
        }
    }

    /// One bit, set or clear.
    pub fn bit(set: bool) -> Self {
        Self::constant(i64::from(set), 1)
    }

    /// What `location` holds.
    pub fn read(location: Location) -> Self {
        Self::Read(Box::new(location))
    }

    /// What a register slice holds.
    pub fn register(register: RegisterRef) -> Self {
        Self::read(Location::Register(register))
    }

    /// What a flag holds.
    pub fn flag(flag: Flag) -> Self {
        Self::read(Location::Flag(flag))
    }

    pub fn binary(op: BitOp, left: Self, right: Self) -> Self {
        Self::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    /// `op` on each of the `lanes` lanes of `left` and `right`.
    pub fn lanes(op: LaneOp, lanes: u16, left: Self, right: Self) -> Self {
        Self::Lanes {
            op,
            lanes,
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    /// The constant `value`, `bits` wide, for widths past 64 bits as well: the
    /// low 64 bits, and the rest shifted into place above them.
    pub fn wide_constant(value: u128, bits: u16) -> Self {
        if bits <= 64 {
            return Self::constant(value as i64, bits);
        }
        let low = Self::constant(value as u64 as i64, 64).zero_extend(bits);
        let high = (value >> 64) as u64;
        if high == 0 {
            return low;
        }
        let high = Self::binary(
            BitOp::ShiftLeft,
            Self::constant(high as i64, 64).zero_extend(bits),
            Self::constant(64, bits),
        );
        Self::or(high, low)
    }

    pub fn unary(op: UnaryBitOp, operand: Self) -> Self {
        Self::Unary {
            op,
            operand: Box::new(operand),
        }
    }

    pub fn compare(op: Comparison, left: Self, right: Self) -> Self {
        Self::Compare {
            op,
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    pub fn sum(left: Self, right: Self) -> Self {
        Self::binary(BitOp::Add, left, right)
    }

    pub fn subtract(left: Self, right: Self) -> Self {
        Self::binary(BitOp::Subtract, left, right)
    }

    pub fn and(left: Self, right: Self) -> Self {
        Self::binary(BitOp::And, left, right)
    }

    pub fn or(left: Self, right: Self) -> Self {
        Self::binary(BitOp::Or, left, right)
    }

    pub fn xor(left: Self, right: Self) -> Self {
        Self::binary(BitOp::Xor, left, right)
    }

    pub fn complement(operand: Self) -> Self {
        Self::unary(UnaryBitOp::Not, operand)
    }

    pub fn negate(operand: Self) -> Self {
        Self::unary(UnaryBitOp::Negate, operand)
    }

    pub fn equal(left: Self, right: Self) -> Self {
        Self::compare(Comparison::Equal, left, right)
    }

    pub fn not_equal(left: Self, right: Self) -> Self {
        Self::compare(Comparison::NotEqual, left, right)
    }

    /// Whether the value is zero, as one bit.
    pub fn is_zero(self) -> Self {
        let bits = self.bits();
        Self::equal(self, Self::constant(0, bits))
    }

    /// Whether the value's top bit is set, as one bit.
    pub fn is_negative(self) -> Self {
        let bits = self.bits();
        Self::compare(Comparison::SignedLess, self, Self::constant(0, bits))
    }

    pub fn select(condition: Self, then: Self, otherwise: Self) -> Self {
        Self::Select {
            condition: Box::new(condition),
            then: Box::new(then),
            otherwise: Box::new(otherwise),
        }
    }

    /// The value widened with zeros to `bits`, or cut to `bits`; itself when it is
    /// already that wide.
    pub fn zero_extend(self, bits: u16) -> Self {
        let width = self.bits();
        if width == bits {
            self
        } else if width > bits {
            self.truncate(bits)
        } else {
            Self::ZeroExtend {
                value: Box::new(self),
                bits,
            }
        }
    }

    /// The value widened with its sign to `bits`, or cut to `bits`; itself when it is
    /// already that wide.
    pub fn sign_extend(self, bits: u16) -> Self {
        let width = self.bits();
        if width == bits {
            self
        } else if width > bits {
            self.truncate(bits)
        } else {
            Self::SignExtend {
                value: Box::new(self),
                bits,
            }
        }
    }

    /// The low `bits` of the value; itself when it is no wider.
    pub fn truncate(self, bits: u16) -> Self {
        if self.bits() <= bits {
            self
        } else {
            Self::Truncate {
                value: Box::new(self),
                bits,
            }
        }
    }

    /// Calls `visit` with every location the value reads, including those inside a
    /// memory address, an outer read before the reads of its address.
    pub fn for_each_read(&self, visit: &mut impl FnMut(&Location)) {
        match self {
            Self::Read(location) => {
                visit(location);
                if let Location::Memory { address, .. } = location.as_ref() {
                    address.for_each_read(visit);
                }
            }
            Self::Binary { left, right, .. }
            | Self::Compare { left, right, .. }
            | Self::Lanes { left, right, .. } => {
                left.for_each_read(visit);
                right.for_each_read(visit);
            }
            Self::Unary { operand: value, .. }
            | Self::ZeroExtend { value, .. }
            | Self::SignExtend { value, .. }
            | Self::Truncate { value, .. } => value.for_each_read(visit),
            Self::Select {
                condition,
                then,
                otherwise,
            } => {
                condition.for_each_read(visit);
                then.for_each_read(visit);
                otherwise.for_each_read(visit);
            }
            Self::Constant { .. }
            | Self::Symbol { .. }
            | Self::Relocation { .. }
            | Self::InstructionAddress { .. }
            | Self::NextAddress { .. }
            | Self::Undefined { .. } => {}
        }
    }

    /// How many bits the value has.
    pub fn bits(&self) -> u16 {
        match self {
            Self::Constant { bits, .. }
            | Self::ZeroExtend { bits, .. }
            | Self::SignExtend { bits, .. }
            | Self::Truncate { bits, .. }
            | Self::Symbol { bits, .. }
            | Self::Relocation { bits, .. }
            | Self::InstructionAddress { bits }
            | Self::NextAddress { bits }
            | Self::Undefined { bits } => *bits,
            Self::Read(location) => location.bits(),
            Self::Binary { left, .. } | Self::Lanes { left, .. } => left.bits(),
            Self::Unary { operand, .. } => operand.bits(),
            Self::Compare { .. } => 1,
            Self::Select { then, .. } => then.bits(),
        }
    }
}

impl fmt::Display for Value {
    /// A compact infix form for messages and tests: `(rax:64 + 8)`, `sext64(m32le[…])`,
    /// `(zero ? 1 : 0)`. Constants print in decimal below 4096 and in hex above.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Constant { value, .. } if *value < 4096 => write!(f, "{value}"),
            Self::Constant { value, .. } => write!(f, "{value:#x}"),
            Self::Read(location) => write!(f, "{location}"),
            Self::Binary { op, left, right } => {
                let symbol = match op {
                    BitOp::Add => "+",
                    BitOp::Subtract => "-",
                    BitOp::Multiply => "*",
                    BitOp::UnsignedDivide => "/u",
                    BitOp::SignedDivide => "/s",
                    BitOp::UnsignedRemainder => "%u",
                    BitOp::SignedRemainder => "%s",
                    BitOp::And => "&",
                    BitOp::Or => "|",
                    BitOp::Xor => "^",
                    BitOp::ShiftLeft => "<<",
                    BitOp::LogicalShiftRight => ">>u",
                    BitOp::ArithmeticShiftRight => ">>s",
                    BitOp::RotateRight => "ror",
                };
                write!(f, "({left} {symbol} {right})")
            }
            Self::Unary { op, operand } => match op {
                UnaryBitOp::Not => write!(f, "~{operand}"),
                UnaryBitOp::Negate => write!(f, "-{operand}"),
                UnaryBitOp::ByteSwap => write!(f, "bswap({operand})"),
            },
            Self::Compare { op, left, right } => {
                let symbol = match op {
                    Comparison::Equal => "==",
                    Comparison::NotEqual => "!=",
                    Comparison::UnsignedLess => "<u",
                    Comparison::UnsignedLessOrEqual => "<=u",
                    Comparison::SignedLess => "<s",
                    Comparison::SignedLessOrEqual => "<=s",
                };
                write!(f, "({left} {symbol} {right})")
            }
            Self::Lanes {
                op,
                lanes,
                left,
                right,
            } => {
                let name = match op {
                    LaneOp::Bit(op) => format!("{op:?}"),
                    LaneOp::Compare(op) => format!("{op:?}"),
                };
                write!(f, "lanes{lanes}.{name}({left}, {right})")
            }
            Self::ZeroExtend { value, bits } => write!(f, "zext{bits}({value})"),
            Self::SignExtend { value, bits } => write!(f, "sext{bits}({value})"),
            Self::Truncate { value, bits } => write!(f, "trunc{bits}({value})"),
            Self::Select {
                condition,
                then,
                otherwise,
            } => write!(f, "({condition} ? {then} : {otherwise})"),
            Self::Symbol { node, .. } => write!(f, "&{node:?}"),
            Self::Relocation { node, .. } => write!(f, "reloc({node:?})"),
            Self::InstructionAddress { .. } => f.write_str("pc"),
            Self::NextAddress { .. } => f.write_str("next"),
            Self::Undefined { .. } => f.write_str("undefined"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Value;

    #[test]
    fn constants_are_cut_to_their_width() {
        assert_eq!(
            Value::constant(-1, 8),
            Value::Constant {
                value: 0xff,
                bits: 8
            }
        );
        assert_eq!(
            Value::constant(-1, 64),
            Value::Constant {
                value: u64::MAX,
                bits: 64
            }
        );
    }

    #[test]
    fn widths_follow_the_operation() {
        let byte = Value::constant(1, 8);
        assert_eq!(byte.clone().zero_extend(32).bits(), 32);
        assert_eq!(byte.clone().zero_extend(8), byte);
        assert_eq!(Value::constant(1, 32).truncate(8).bits(), 8);
        assert_eq!(byte.is_zero().bits(), 1);
    }
}
