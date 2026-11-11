use crate::{Expression, ParameterKind, ValueType};
use serde::{Deserialize, Serialize};
use uast_core::Span;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parameter {
    pub name: String,
    pub value_type: ValueType,
    pub span: Span,
    /// The value it takes when no argument is given, evaluated each time.
    #[serde(default)]
    pub default: Option<Expression>,
    #[serde(default)]
    pub kind: ParameterKind,
}

impl Parameter {
    /// A positional parameter with no default.
    pub fn new(name: impl Into<String>, value_type: ValueType, span: Span) -> Self {
        Self {
            name: name.into(),
            value_type,
            span,
            default: None,
            kind: ParameterKind::Positional,
        }
    }
}
