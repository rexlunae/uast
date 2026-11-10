use crate::{Parameter, ValueType};
use serde::{Deserialize, Serialize};
use uast_core::Span;

/// A function the program calls but does not define, such as one a lifted program
/// calls through its import table. Calls to it are checked against this signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declaration {
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub return_type: ValueType,
    pub span: Span,
}
