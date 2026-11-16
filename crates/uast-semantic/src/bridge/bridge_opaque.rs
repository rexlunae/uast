use crate::bridge::{BridgeName, BridgeSide};
use serde::{Deserialize, Serialize};
use uast_core::Span;

/// A type one side of a bridge defines and the other only passes around,
/// behind a reference or an owning pointer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeOpaque {
    pub name: BridgeName,
    /// The side that defines it.
    pub defined_by: BridgeSide,
    /// The path, on the declaring side, of the type it is another name
    /// for (`type Token = crate::tokens::Token;`), when the declaration
    /// gives one: a type another bridge already declares.
    pub alias_of: Option<Vec<String>>,
    /// The condition it is declared under, as written, when it has one.
    pub condition: Option<String>,
    pub span: Span,
}
