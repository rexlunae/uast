use crate::{Expression, Statement};
use serde::{Deserialize, Serialize};

/// One `except` (or `catch`) of a [`Try`](crate::Statement::Try).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handler {
    /// The class, or tuple of classes, an exception must be an instance of
    /// for this handler to take it; `None` takes any.
    pub matches: Option<Expression>,
    /// The variable the exception is bound to while `body` runs.
    pub name: Option<String>,
    pub body: Vec<Statement>,
}
