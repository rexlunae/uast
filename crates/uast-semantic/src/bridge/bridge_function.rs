use crate::bridge::{BridgeName, BridgeParameter, BridgeReceiver, BridgeSide, BridgeType};
use serde::{Deserialize, Serialize};
use uast_core::Span;

/// A function one side of a bridge defines and the other calls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeFunction {
    /// Its names. A method or a type's own function is a member of its
    /// type on the foreign side, in that type's namespace.
    pub name: BridgeName,
    /// The side that defines it. On the declaring side it is the
    /// function of its name in the scope that holds the bridge's
    /// declaration (the module around a `#[cxx::bridge]` module), or the
    /// method of its receiver's type there.
    pub defined_by: BridgeSide,
    /// The object it is a method of, when it is one.
    pub receiver: Option<BridgeReceiver>,
    /// The type it belongs to without being called on an object of it
    /// (a static member function in C++, an associated function in
    /// Rust), by the type's name on the declaring side.
    pub of_type: Option<String>,
    /// Its parameters, without the receiver.
    pub parameters: Vec<BridgeParameter>,
    /// What it gives back, or `None` for nothing.
    pub returns: Option<BridgeType>,
    /// Whether it can fail instead of giving its result (`Result<T>` on
    /// the Rust side, an exception on the C++ side).
    pub fallible: bool,
    /// Whether calling it is marked unsafe on the declaring side.
    pub is_unsafe: bool,
    /// The condition it is declared under, as written (`cfg(...)`'s
    /// argument), when it has one.
    pub condition: Option<String>,
    pub span: Span,
}
