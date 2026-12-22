use crate::{Expression, Pattern, Statement};
use serde::{Deserialize, Serialize};

/// One arm of a [`Statement::Match`](crate::Statement::Match).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchArm {
    pub pattern: Pattern,
    /// Optional boolean guard evaluated with the pattern's bindings in scope.
    #[serde(default)]
    pub guard: Option<Expression>,
    pub body: Vec<Statement>,
}
