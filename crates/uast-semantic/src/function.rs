use crate::{Parameter, Statement, ValueType};
use serde::{Deserialize, Serialize};
use uast_core::Span;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Function {
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub return_type: ValueType,
    pub body: Vec<Statement>,
    pub span: Span,
}
