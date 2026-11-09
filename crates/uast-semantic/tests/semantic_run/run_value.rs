use uast_semantic::{Signedness, ValueType};

/// A value a semantic program computes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunValue {
    Fixed {
        bits: u16,
        signedness: Signedness,
        /// The bits, the rest clear.
        value: u128,
    },
    Boolean(bool),
    Pointer(u64),
    Unit,
}

pub fn mask(bits: u16) -> u128 {
    if bits >= 128 {
        u128::MAX
    } else {
        (1u128 << bits) - 1
    }
}

impl RunValue {
    pub fn fixed(value: u128, ty: ValueType) -> Self {
        match ty {
            ValueType::Fixed { bits, signedness } => Self::Fixed {
                bits,
                signedness,
                value: value & mask(bits),
            },
            ValueType::Pointer => Self::Pointer(value as u64),
            ValueType::Boolean => Self::Boolean(value != 0),
            other => panic!("no {other:?} from bits"),
        }
    }

    /// The bits as an unsigned number.
    pub fn bits(self) -> u128 {
        match self {
            Self::Fixed { value, .. } => value,
            Self::Boolean(value) => u128::from(value),
            Self::Pointer(value) => u128::from(value),
            Self::Unit => 0,
        }
    }

    /// The value as a number, read by its signedness.
    pub fn number(self) -> i128 {
        match self {
            Self::Fixed {
                bits,
                signedness: Signedness::Signed,
                value,
            } if bits < 128 => {
                let shift = 128 - u32::from(bits);
                ((value << shift) as i128) >> shift
            }
            other => other.bits() as i128,
        }
    }
}
