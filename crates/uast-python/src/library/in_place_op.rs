//! The operators Python has an augmented assignment for.

use uast_semantic::BinaryOp;

/// An operator Python has an augmented assignment (`target op= value`)
/// for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum InPlaceOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    FloorDivide,
    Modulo,
    Power,
    ShiftLeft,
    ShiftRight,
    BitAnd,
    BitOr,
    BitXor,
}

impl InPlaceOp {
    pub(crate) const ALL: [InPlaceOp; 12] = [
        InPlaceOp::Add,
        InPlaceOp::Subtract,
        InPlaceOp::Multiply,
        InPlaceOp::Divide,
        InPlaceOp::FloorDivide,
        InPlaceOp::Modulo,
        InPlaceOp::Power,
        InPlaceOp::ShiftLeft,
        InPlaceOp::ShiftRight,
        InPlaceOp::BitAnd,
        InPlaceOp::BitOr,
        InPlaceOp::BitXor,
    ];

    /// The one `op= ` is, `None` for an operator with no augmented
    /// assignment. A remainder is Python's `%`.
    pub(crate) fn of(op: BinaryOp) -> Option<InPlaceOp> {
        use BinaryOp as B;
        Some(match op {
            B::Add => InPlaceOp::Add,
            B::Subtract => InPlaceOp::Subtract,
            B::Multiply => InPlaceOp::Multiply,
            B::Divide => InPlaceOp::Divide,
            B::FloorDivide => InPlaceOp::FloorDivide,
            B::Modulo | B::Remainder => InPlaceOp::Modulo,
            B::Power => InPlaceOp::Power,
            B::ShiftLeft => InPlaceOp::ShiftLeft,
            B::ShiftRight => InPlaceOp::ShiftRight,
            B::BitAnd => InPlaceOp::BitAnd,
            B::BitOr => InPlaceOp::BitOr,
            B::BitXor => InPlaceOp::BitXor,
            _ => return None,
        })
    }

    /// The binary operator it applies.
    pub(crate) fn binary(self) -> BinaryOp {
        match self {
            InPlaceOp::Add => BinaryOp::Add,
            InPlaceOp::Subtract => BinaryOp::Subtract,
            InPlaceOp::Multiply => BinaryOp::Multiply,
            InPlaceOp::Divide => BinaryOp::Divide,
            InPlaceOp::FloorDivide => BinaryOp::FloorDivide,
            InPlaceOp::Modulo => BinaryOp::Modulo,
            InPlaceOp::Power => BinaryOp::Power,
            InPlaceOp::ShiftLeft => BinaryOp::ShiftLeft,
            InPlaceOp::ShiftRight => BinaryOp::ShiftRight,
            InPlaceOp::BitAnd => BinaryOp::BitAnd,
            InPlaceOp::BitOr => BinaryOp::BitOr,
            InPlaceOp::BitXor => BinaryOp::BitXor,
        }
    }

    /// The member a class defines it with, as Python names it.
    pub(crate) fn method(self) -> &'static str {
        match self {
            InPlaceOp::Add => "__iadd__",
            InPlaceOp::Subtract => "__isub__",
            InPlaceOp::Multiply => "__imul__",
            InPlaceOp::Divide => "__itruediv__",
            InPlaceOp::FloorDivide => "__ifloordiv__",
            InPlaceOp::Modulo => "__imod__",
            InPlaceOp::Power => "__ipow__",
            InPlaceOp::ShiftLeft => "__ilshift__",
            InPlaceOp::ShiftRight => "__irshift__",
            InPlaceOp::BitAnd => "__iand__",
            InPlaceOp::BitOr => "__ior__",
            InPlaceOp::BitXor => "__ixor__",
        }
    }

    /// The name of the built-in a lowered `target op= value` calls: the
    /// method's, marked as no program's.
    pub(crate) fn symbol(self) -> &'static str {
        match self {
            InPlaceOp::Add => "$__iadd__",
            InPlaceOp::Subtract => "$__isub__",
            InPlaceOp::Multiply => "$__imul__",
            InPlaceOp::Divide => "$__itruediv__",
            InPlaceOp::FloorDivide => "$__ifloordiv__",
            InPlaceOp::Modulo => "$__imod__",
            InPlaceOp::Power => "$__ipow__",
            InPlaceOp::ShiftLeft => "$__ilshift__",
            InPlaceOp::ShiftRight => "$__irshift__",
            InPlaceOp::BitAnd => "$__iand__",
            InPlaceOp::BitOr => "$__ior__",
            InPlaceOp::BitXor => "$__ixor__",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::InPlaceOp;

    #[test]
    fn symbol_is_the_marked_method() {
        for op in InPlaceOp::ALL {
            assert_eq!(op.symbol(), format!("${}", op.method()));
            assert_eq!(InPlaceOp::of(op.binary()), Some(op));
        }
    }
}
