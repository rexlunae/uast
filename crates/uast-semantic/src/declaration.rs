use crate::{Parameter, ValueType};
use serde::{Deserialize, Serialize};
use uast_core::Span;

/// Something the program uses but does not define, by name: a function such as
/// one a lifted program calls through its import table, checked against this
/// signature, or a system's constant ([`DeclarationKind`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declaration {
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub return_type: ValueType,
    pub span: Span,
    #[serde(default)]
    pub kind: crate::DeclarationKind,
}
