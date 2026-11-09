use crate::{SymbolId, ValueType};
use serde::{Deserialize, Serialize};
use uast_core::Span;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Symbol {
    pub id: SymbolId,
    pub name: String,
    pub value_type: ValueType,
    pub declaration: Span,
}
