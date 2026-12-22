use crate::{Statement, ValueType};
use serde::{Deserialize, Serialize};

/// One typed `catch` handler of a [`Statement::TypedTry`](crate::Statement::TypedTry).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypedHandler {
    /// The static exception type this handler catches; `None` catches any exception.
    #[serde(default)]
    pub exception_type: Option<ValueType>,
    /// Variable name bound to the caught exception while `body` runs.
    #[serde(default)]
    pub name: Option<String>,
    pub body: Vec<Statement>,
}
