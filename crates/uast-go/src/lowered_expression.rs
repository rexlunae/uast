use crate::GoType;
use uast_semantic::{Expression, Statement};

/// One lowered expression: the statements that must precede it, its
/// expression tree, and its Go-level type.
#[derive(Debug, Clone)]
pub struct LoweredExpression {
    pub prelude: Vec<Statement>,
    pub value: Expression,
    pub ty: GoType,
}

impl LoweredExpression {
    /// An expression with no prelude.
    pub fn new(value: Expression, ty: GoType) -> Self {
        Self {
            prelude: Vec::new(),
            value,
            ty,
        }
    }

    /// An expression with a prelude.
    pub fn with_prelude(prelude: Vec<Statement>, value: Expression, ty: GoType) -> Self {
        Self { prelude, value, ty }
    }
}
