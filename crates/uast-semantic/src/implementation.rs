use crate::TypeId;
use serde::{Deserialize, Serialize};

/// A record that implements an interface: for each method of the
/// interface, the function of the program that is the method for a value
/// of the record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Implementation {
    /// The [`Interface`](crate::TypeDefinition::Interface).
    pub interface: TypeId,
    /// The record that implements it.
    pub of: TypeId,
    /// The function for each method, in the order of the interface's
    /// methods, by its name in
    /// [`Program::functions`](crate::Program::functions). It takes a
    /// borrow of the record that always reaches one, which writes only
    /// where the method's receiver does, then the method's other
    /// parameters, and gives what the method gives.
    pub functions: Vec<String>,
}
