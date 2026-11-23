use crate::{BinaryOp, Expression, ExpressionKind as K, UnaryOp, ValueType};

/// One of what a reference or an address is made from
/// ([`Addressed`](super::Addressed)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Origin<'e> {
    /// A variable, a parameter or a global, by its name: what it is, or
    /// what of it is borrowed, has its address taken or is moved.
    Variable(&'e str),
    /// What a call of a function gives, by the function's name.
    Result(&'e str),
}

impl<'e> Origin<'e> {
    /// What `e` is made from, where it is a reference or an address:
    /// each name it is, each place it is borrowed, taken the address of
    /// or moved from, and each call whose result it is, through each of
    /// two values it is one of, a conversion to a reference or an
    /// address, and the arithmetic of an address. A number is no
    /// address, unless it is one converted to a number and converted
    /// back, which arithmetic on numbers carries: a truth value, such
    /// as a null test or any comparison, carries none. What it reads out
    /// of a value or from memory is not followed.
    pub(crate) fn of(e: &'e Expression) -> Vec<Self> {
        let mut origins = vec![];
        Self::find(e, &mut origins);
        origins
    }

    /// [`of`](Self::of) `e`, a reference or an address.
    fn find(e: &'e Expression, out: &mut Vec<Self>) {
        match &e.kind {
            K::Name(name) => out.push(Self::Variable(name)),
            K::Borrow { place, .. } | K::Address(place) | K::Move { place } => {
                out.push(Self::Variable(&place.root));
            }
            K::Call { function, .. } => out.push(Self::Result(function)),
            K::Conditional {
                then_value,
                else_value,
                ..
            } => {
                Self::find(then_value, out);
                Self::find(else_value, out);
            }
            K::Convert {
                value,
                to: ValueType::Reference(_),
            } => Self::find(value, out),
            K::Convert {
                value,
                to: ValueType::Pointer,
            } => Self::carried(value, out),
            // An address and a number added, or a number taken from an
            // address.
            K::Binary {
                op: BinaryOp::Add | BinaryOp::Subtract,
                left,
                right,
            } => {
                Self::find(left, out);
                Self::find(right, out);
            }
            _ => {}
        }
    }

    /// [`of`](Self::of) `e`, a number converted to an address: an
    /// address it is made from where it was one converted to a number.
    fn carried(e: &'e Expression, out: &mut Vec<Self>) {
        use BinaryOp as B;
        match &e.kind {
            K::Convert { value, .. } => Self::carried(value, out),
            K::Conditional {
                then_value,
                else_value,
                ..
            } => {
                Self::carried(then_value, out);
                Self::carried(else_value, out);
            }
            K::Binary { op, left, right } => match op {
                B::Add
                | B::Subtract
                | B::Multiply
                | B::Divide
                | B::FloorDivide
                | B::Modulo
                | B::Remainder
                | B::BitAnd
                | B::BitOr
                | B::BitXor
                | B::ShiftLeft
                | B::ShiftRight
                | B::Power => {
                    Self::carried(left, out);
                    Self::carried(right, out);
                }
                B::Equal
                | B::NotEqual
                | B::Less
                | B::LessEqual
                | B::Greater
                | B::GreaterEqual
                | B::And
                | B::Or
                | B::In
                | B::NotIn
                | B::Is
                | B::IsNot => {}
            },
            K::Unary {
                op: UnaryOp::Negate | UnaryOp::BitNot,
                operand,
            } => Self::carried(operand, out),
            _ => Self::find(e, out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Signedness;
    use uast_core::Span;

    const U64: ValueType = ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Unsigned,
    };

    fn e(kind: K) -> Expression {
        Expression::new(kind, Span::EMPTY)
    }
    fn name(n: &str) -> Expression {
        e(K::Name(n.into()))
    }
    fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
        e(K::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        })
    }
    fn convert(to: ValueType, value: Expression) -> Expression {
        e(K::Convert {
            to,
            value: Box::new(value),
        })
    }
    fn number(value: u64) -> Expression {
        e(K::Literal(crate::Literal::Fixed {
            value: value.to_string(),
            bits: 64,
            signedness: Signedness::Unsigned,
        }))
    }

    /// Null tests, and any number made of them, are made from no
    /// address; an address with a number added is made from the
    /// address, and so is a number made from it converted back to
    /// one, through arithmetic on the number. A number made from an
    /// address that is not converted back is made from none.
    #[test]
    fn only_an_address_is_made_from_one() {
        let null = || convert(ValueType::Pointer, number(0));
        let tests = binary(
            BinaryOp::BitOr,
            convert(U64, binary(BinaryOp::NotEqual, name("a"), null())),
            convert(U64, binary(BinaryOp::Equal, name("b"), null())),
        );
        assert_eq!(Origin::of(&tests), vec![]);
        assert_eq!(
            Origin::of(&convert(ValueType::Pointer, tests.clone())),
            vec![]
        );
        assert_eq!(
            Origin::of(&binary(BinaryOp::Add, name("p"), number(8))),
            vec![Origin::Variable("p")]
        );
        let aligned = binary(BinaryOp::BitAnd, convert(U64, name("p")), number(8));
        assert_eq!(Origin::of(&aligned), vec![]);
        assert_eq!(
            Origin::of(&convert(ValueType::Pointer, aligned)),
            vec![Origin::Variable("p")]
        );
    }
}
