use uast_semantic::{
    ArithmeticMode, BinaryOp, FloatFormat, Signedness, TypeId, UnaryOp, ValueType,
};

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

/// Canonical string encoding for an [`ArithmeticMode`] passed to `$machine` ops.
pub(crate) fn arithmetic_mode_name(mode: ArithmeticMode) -> &'static str {
    match mode {
        ArithmeticMode::Wrapping => "wrapping",
        ArithmeticMode::Checked => "checked",
        ArithmeticMode::Saturating => "saturating",
        ArithmeticMode::Trapping => "trapping",
        ArithmeticMode::UndefinedOnOverflow => "undefined",
    }
}

/// Parses an [`ArithmeticMode`] encoded by [`arithmetic_mode_name`].
pub(crate) fn arithmetic_mode_from_name(name: &str) -> Option<ArithmeticMode> {
    Some(match name {
        "wrapping" => ArithmeticMode::Wrapping,
        "checked" => ArithmeticMode::Checked,
        "saturating" => ArithmeticMode::Saturating,
        "trapping" => ArithmeticMode::Trapping,
        "undefined" => ArithmeticMode::UndefinedOnOverflow,
        _ => return None,
    })
}

/// Canonical string encoding for a checked binary operator passed to `$machine`.
pub(crate) fn checked_binary_op_name(op: BinaryOp) -> Option<&'static str> {
    Some(match op {
        BinaryOp::Add => "add",
        BinaryOp::Subtract => "sub",
        BinaryOp::Multiply => "mul",
        BinaryOp::Divide => "div",
        BinaryOp::Remainder => "rem",
        BinaryOp::ShiftLeft => "shl",
        BinaryOp::ShiftRight => "shr",
        _ => return None,
    })
}

/// Parses a checked binary operator encoded by [`checked_binary_op_name`].
pub(crate) fn checked_binary_op_from_name(name: &str) -> Option<BinaryOp> {
    Some(match name {
        "add" => BinaryOp::Add,
        "sub" => BinaryOp::Subtract,
        "mul" => BinaryOp::Multiply,
        "div" => BinaryOp::Divide,
        "rem" => BinaryOp::Remainder,
        "shl" => BinaryOp::ShiftLeft,
        "shr" => BinaryOp::ShiftRight,
        _ => return None,
    })
}

/// Canonical string encoding for a checked unary operator passed to `$machine`.
pub(crate) fn checked_unary_op_name(op: UnaryOp) -> Option<&'static str> {
    Some(match op {
        UnaryOp::Negate => "neg",
        _ => return None,
    })
}

/// Parses a checked unary operator encoded by [`checked_unary_op_name`].
pub(crate) fn checked_unary_op_from_name(name: &str) -> Option<UnaryOp> {
    Some(match name {
        "neg" => UnaryOp::Negate,
        _ => return None,
    })
}

fn float_format_name(format: FloatFormat) -> &'static str {
    match format {
        FloatFormat::F16 => "f16",
        FloatFormat::F32 => "f32",
        FloatFormat::F64 => "f64",
        FloatFormat::F128 => "f128",
    }
}

fn float_format_from_name(name: &str) -> Option<FloatFormat> {
    Some(match name {
        "f16" => FloatFormat::F16,
        "f32" => FloatFormat::F32,
        "f64" => FloatFormat::F64,
        "f128" => FloatFormat::F128,
        _ => return None,
    })
}

/// Lossless string encoding of a [`ValueType`] for `$machine.typed_raise`.
pub(crate) fn encode_value_type(ty: ValueType) -> String {
    match ty {
        ValueType::Integer => "int".into(),
        ValueType::Float => "f64".into(),
        ValueType::Float32 => "f32".into(),
        ValueType::Boolean => "bool".into(),
        ValueType::String => "str".into(),
        ValueType::Bytes => "bytes".into(),
        ValueType::Unit => "unit".into(),
        ValueType::Fixed { bits, signedness } => format!(
            "fixed:{}:{}",
            if signedness == Signedness::Signed {
                's'
            } else {
                'u'
            },
            bits
        ),
        ValueType::Vector {
            lanes,
            bits,
            signedness,
        } => format!(
            "vec:{lanes}:{}:{}",
            if signedness == Signedness::Signed {
                's'
            } else {
                'u'
            },
            bits
        ),
        ValueType::Pointer => "ptr".into(),
        ValueType::Aggregate(id) => format!("agg:{}", id.0),
        ValueType::Reference(id) => format!("ref:{}", id.0),
        ValueType::Dynamic => "dyn".into(),
        ValueType::Char => "char".into(),
        ValueType::Never => "never".into(),
        ValueType::Float16 => "f16".into(),
        ValueType::Float128 => "f128".into(),
        ValueType::Decimal { precision, scale } => format!("dec:{precision}:{scale}"),
        ValueType::Complex { format } => format!("cplx:{}", float_format_name(format)),
        ValueType::FloatVector { lanes, format } => {
            format!("fvec:{lanes}:{}", float_format_name(format))
        }
        ValueType::TypeParam(idx) => format!("tparam:{idx}"),
    }
}

/// Decodes a [`ValueType`] produced by [`encode_value_type`].
pub(crate) fn decode_value_type(encoded: &str) -> Option<ValueType> {
    Some(match encoded {
        "int" => ValueType::Integer,
        "f64" => ValueType::Float,
        "f32" => ValueType::Float32,
        "bool" => ValueType::Boolean,
        "str" => ValueType::String,
        "bytes" => ValueType::Bytes,
        "unit" => ValueType::Unit,
        "ptr" => ValueType::Pointer,
        "dyn" => ValueType::Dynamic,
        "char" => ValueType::Char,
        "never" => ValueType::Never,
        "f16" => ValueType::Float16,
        "f128" => ValueType::Float128,
        _ => {
            let mut parts = encoded.split(':');
            match parts.next()? {
                "fixed" => {
                    let signedness = match parts.next()? {
                        "s" => Signedness::Signed,
                        "u" => Signedness::Unsigned,
                        _ => return None,
                    };
                    let bits = parts.next()?.parse().ok()?;
                    ValueType::Fixed { bits, signedness }
                }
                "vec" => {
                    let lanes = parts.next()?.parse().ok()?;
                    let signedness = match parts.next()? {
                        "s" => Signedness::Signed,
                        "u" => Signedness::Unsigned,
                        _ => return None,
                    };
                    let bits = parts.next()?.parse().ok()?;
                    ValueType::Vector {
                        lanes,
                        bits,
                        signedness,
                    }
                }
                "agg" => ValueType::Aggregate(TypeId(parts.next()?.parse().ok()?)),
                "ref" => ValueType::Reference(TypeId(parts.next()?.parse().ok()?)),
                "dec" => ValueType::Decimal {
                    precision: parts.next()?.parse().ok()?,
                    scale: parts.next()?.parse().ok()?,
                },
                "cplx" => ValueType::Complex {
                    format: float_format_from_name(parts.next()?)?,
                },
                "fvec" => ValueType::FloatVector {
                    lanes: parts.next()?.parse().ok()?,
                    format: float_format_from_name(parts.next()?)?,
                },
                "tparam" => ValueType::TypeParam(parts.next()?.parse().ok()?),
                _ => return None,
            }
        }
    })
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
