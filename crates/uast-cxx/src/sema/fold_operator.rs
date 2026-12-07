use crate::syntax::{AssignOperator, BinaryOperator, Operator};

/// The operator a fold expression folds with: any binary operator but
/// `<=>`, an assignment, or the comma ([expr.prim.fold]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FoldOperator {
    Binary(BinaryOperator),
    Assign(AssignOperator),
    Comma,
}

impl FoldOperator {
    /// The fold operator a token is, if it is one.
    pub(crate) fn from_token(token: &str) -> Option<Self> {
        let op = Operator::from_token(token)?;
        if op == Operator::Comma {
            return Some(Self::Comma);
        }
        if let Some(a) = op.assignment() {
            return Some(Self::Assign(a));
        }
        op.binary()
            .filter(|b| *b != BinaryOperator::ThreeWay)
            .map(Self::Binary)
    }
}
