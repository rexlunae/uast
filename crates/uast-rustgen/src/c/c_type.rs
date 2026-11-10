#[allow(unused_imports)]
use super::*;

/// A C type, as far as the supported subset goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CType {
    Int {
        bits: u16,
        signed: bool,
    },
    Bool,
    Void,
    Pointer(Box<CType>),
    /// The `int` 0 or 1 a comparison or logical operator yields, held as a
    /// semantic Boolean until it is used as a number.
    Truth,
}

impl CType {
    pub(crate) const INT: CType = CType::Int {
        bits: 32,
        signed: true,
    };
    pub(crate) const SIZE_T: CType = CType::Int {
        bits: 64,
        signed: false,
    };
    pub(crate) const PTRDIFF_T: CType = CType::Int {
        bits: 64,
        signed: true,
    };
    pub(crate) fn value_type(&self) -> ValueType {
        match self {
            CType::Int { bits, signed } => ValueType::Fixed {
                bits: *bits,
                signedness: if *signed {
                    Signedness::Signed
                } else {
                    Signedness::Unsigned
                },
            },
            CType::Bool | CType::Truth => ValueType::Boolean,
            CType::Void => ValueType::Unit,
            CType::Pointer(_) => ValueType::Pointer,
        }
    }
    pub(crate) fn size(&self) -> Option<u64> {
        match self {
            CType::Int { bits, .. } => Some(u64::from(*bits) / 8),
            CType::Bool => Some(1),
            CType::Pointer(_) => Some(8),
            CType::Truth => Some(4),
            CType::Void => None,
        }
    }
    pub(crate) fn is_integer(&self) -> bool {
        matches!(self, CType::Int { .. } | CType::Bool | CType::Truth)
    }
}
