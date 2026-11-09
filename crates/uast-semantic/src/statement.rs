use crate::{Expression, ValueType};
use serde::{Deserialize, Serialize};
use uast_core::Span;
/// Blocks have lexical scope. Frontends must lower their source scope rules explicitly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Statement {
    Let {
        name: String,
        value_type: Option<ValueType>,
        value: Expression,
        span: Span,
    },
    Assign {
        name: String,
        value: Expression,
        span: Span,
    },
    If {
        condition: Expression,
        then_body: Vec<Statement>,
        else_body: Vec<Statement>,
    },
    While {
        condition: Expression,
        body: Vec<Statement>,
    },
    Return {
        value: Expression,
    },
    Print {
        values: Vec<Expression>,
    },
    Assert {
        condition: Expression,
    },
    Evaluate {
        value: Expression,
    },
}
