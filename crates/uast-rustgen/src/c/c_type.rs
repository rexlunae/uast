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
    /// A struct or union: the semantic record it lowers to.
    Record(TypeId),
    /// `length` elements of `element`; `id` is the semantic array type.
    Array {
        element: Box<CType>,
        length: u64,
        id: TypeId,
    },
    /// An array whose length its declaration leaves out (`int a[]`): a
    /// parameter, which is a pointer, or a variable whose initializer gives
    /// the length.
    Unsized(Box<CType>),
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
    pub(crate) const CHAR: CType = CType::Int {
        bits: 8,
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
            CType::Pointer(_) | CType::Unsized(_) => ValueType::Pointer,
            CType::Record(id) | CType::Array { id, .. } => ValueType::Aggregate(*id),
        }
    }
    pub(crate) fn is_integer(&self) -> bool {
        matches!(self, CType::Int { .. } | CType::Bool | CType::Truth)
    }
    pub(crate) fn is_aggregate(&self) -> bool {
        matches!(self, CType::Record(_) | CType::Array { .. })
    }
}
