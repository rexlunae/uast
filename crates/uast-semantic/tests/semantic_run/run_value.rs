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
    /// A vector of `lanes` lanes of `bits` each, lane 0 in the lowest bits.
    Vector {
        lanes: u16,
        bits: u16,
        signedness: Signedness,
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
            ValueType::Vector {
                lanes,
                bits,
                signedness,
            } => Self::Vector {
                lanes,
                bits,
                signedness,
                value: value & mask(lanes * bits),
            },
            ValueType::Pointer => Self::Pointer(value as u64),
            ValueType::Boolean => Self::Boolean(value != 0),
            other => panic!("no {other:?} from bits"),
        }
    }

    /// The bits as an unsigned number.
    pub fn bits(self) -> u128 {
        match self {
            Self::Fixed { value, .. } | Self::Vector { value, .. } => value,
            Self::Boolean(value) => u128::from(value),
            Self::Pointer(value) => u128::from(value),
            Self::Unit => 0,
        }
    }

    /// The lanes of a vector, each as a `Fixed` value; a `Fixed` value is its only
    /// lane.
    pub fn lanes(self) -> Vec<RunValue> {
        match self {
            Self::Vector {
                lanes,
                bits,
                signedness,
                value,
            } => (0..lanes)
                .map(|lane| {
                    Self::fixed(
                        value >> (u32::from(lane) * u32::from(bits)),
                        ValueType::Fixed { bits, signedness },
                    )
                })
                .collect(),
            other => vec![other],
        }
    }

    /// The vector of type `ty` with these lanes.
    pub fn from_lanes(lanes: &[RunValue], ty: ValueType) -> Self {
        let ValueType::Vector { bits, .. } = ty else {
            panic!("{ty:?} is not a vector");
        };
        let value = lanes.iter().enumerate().fold(0u128, |sum, (index, lane)| {
            sum | ((lane.bits() & mask(bits)) << (index as u32 * u32::from(bits)))
        });
        Self::fixed(value, ty)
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
