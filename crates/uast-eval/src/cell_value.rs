use crate::Value;
use std::cell::RefCell;

/// Runtime representation of a [`TypeDefinition::Cell`](uast_semantic::TypeDefinition::Cell) value.
pub(crate) struct CellValue(pub(crate) RefCell<Value>);
