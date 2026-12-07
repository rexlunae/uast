use uast_semantic::{Signedness, ValueType};

/// A value memory holds in its own bytes, as a load or store names it: an
/// integer of a width and signedness, a pointer, a float or a Boolean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Scalar {
    Integer {
        bits: u16,
        signed: bool,
    },
    /// An address, eight bytes.
    Pointer,
    /// An IEEE-754 binary64 float, eight bytes.
    Float,
    /// An IEEE-754 binary32 float, four bytes.
    Float32,
    /// One byte, zero or one.
    Boolean,
}

impl Scalar {
    /// The scalar a value of `ty` is in memory, if it is one.
    pub(crate) fn of(ty: ValueType) -> Option<Self> {
        Some(match ty {
            ValueType::Fixed { bits, signedness } if matches!(bits, 8 | 16 | 32 | 64 | 128) => {
                Self::Integer {
                    bits,
                    signed: signedness == Signedness::Signed,
                }
            }
            ValueType::Pointer => Self::Pointer,
            ValueType::Float => Self::Float,
            ValueType::Float32 => Self::Float32,
            ValueType::Boolean => Self::Boolean,
            _ => return None,
        })
    }

    /// How many bytes it takes.
    pub(crate) fn size(self) -> u64 {
        match self {
            Self::Integer { bits, .. } => u64::from(bits / 8),
            Self::Pointer | Self::Float => 8,
            Self::Float32 => 4,
            Self::Boolean => 1,
        }
    }

    /// Its name in a load or store the machine lowering writes.
    pub(crate) fn name(self) -> String {
        match self {
            Self::Integer { bits, signed } => format!("{}{bits}", if signed { 'i' } else { 'u' }),
            Self::Pointer => "p".into(),
            Self::Float => "f".into(),
            Self::Float32 => "f32".into(),
            Self::Boolean => "b".into(),
        }
    }

    /// The scalar a load or store names.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "p" => Self::Pointer,
            "f" => Self::Float,
            "f32" => Self::Float32,
            "b" => Self::Boolean,
            _ => {
                let signed = match name.as_bytes().first()? {
                    b'i' => true,
                    b'u' => false,
                    _ => return None,
                };
                let bits: u16 = name[1..].parse().ok()?;
                if !matches!(bits, 8 | 16 | 32 | 64 | 128) {
                    return None;
                }
                Self::Integer { bits, signed }
            }
        })
    }
}

/// `value` kept to its low `bits`, read as signed or not: what a `Fixed`
/// integer of that width holds after arithmetic that wraps.
pub(crate) fn wrap(value: i128, bits: u16, signed: bool) -> i128 {
    if bits >= 128 {
        // An unsigned 128-bit value above the signed range is not held
        // apart from its signed reading.
        return value;
    }
    let mask = (1u128 << bits) - 1;
    let low = (value as u128) & mask;
    if signed && low >> (bits - 1) == 1 {
        (low | !mask) as i128
    } else {
        low as i128
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_values_wrap() {
        for s in [
            Scalar::Integer {
                bits: 8,
                signed: true,
            },
            Scalar::Integer {
                bits: 64,
                signed: false,
            },
            Scalar::Pointer,
            Scalar::Float,
            Scalar::Float32,
            Scalar::Boolean,
        ] {
            assert_eq!(Scalar::from_name(&s.name()), Some(s));
        }
        assert_eq!(Scalar::from_name("i12"), None);
        assert_eq!(wrap(255, 8, true), -1);
        assert_eq!(wrap(-1, 8, false), 255);
        assert_eq!(wrap(1 << 32, 32, false), 0);
        assert_eq!(wrap(0x8000_0000, 32, true), -0x8000_0000);
    }
}
