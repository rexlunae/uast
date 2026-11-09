use crate::ValueType;
use serde::{Deserialize, Serialize};
use uast_core::Span;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parameter {
    pub name: String,
    pub value_type: ValueType,
    pub span: Span,
}
