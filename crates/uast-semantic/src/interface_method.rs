use crate::{Parameter, ValueType};
use serde::{Deserialize, Serialize};

/// One method of an [`Interface`](crate::TypeDefinition::Interface): what
/// a call through the interface passes and is given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterfaceMethod {
    /// What it is called in its interface; the methods of one interface
    /// have names that differ.
    pub name: String,
    /// The name it is called by, as a function is
    /// ([`Call`](crate::ExpressionKind::Call)): one no function,
    /// declaration or other method of the program has.
    pub function: String,
    /// Its parameters. The first is the receiver: a borrow of the
    /// interface that always reaches a value.
    pub parameters: Vec<Parameter>,
    pub return_type: ValueType,
}
