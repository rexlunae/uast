use crate::Value;
use std::cell::RefCell;

/// Runtime representation of a [`TypeDefinition::ThreadHandle`](uast_semantic::TypeDefinition::ThreadHandle).
pub(crate) struct HandleValue(pub(crate) RefCell<Option<Value>>);
