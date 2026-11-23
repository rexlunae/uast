use crate::{Expression, ExpressionKind as K};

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
    /// two values it is one of, a conversion and the arithmetic of an
    /// address. What it reads out of a value or from memory is not
    /// followed.
    pub(crate) fn of(e: &'e Expression) -> Vec<Self> {
        let mut origins = vec![];
        Self::find(e, &mut origins);
        origins
    }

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
            K::Convert { value, .. } => Self::find(value, out),
            K::Binary { left, right, .. } => {
                Self::find(left, out);
                Self::find(right, out);
            }
            _ => {}
        }
    }
}
