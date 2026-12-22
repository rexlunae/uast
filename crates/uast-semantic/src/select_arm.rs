use crate::{Expression, Statement};
use serde::{Deserialize, Serialize};

/// One channel arm of a [`Statement::Select`](crate::Statement::Select).
///
/// When `send_value` is `None`, the arm receives from `channel` and optionally binds
/// the received value to `binding`. When `send_value` is `Some`, the arm sends that
/// value on `channel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectArm {
    pub channel: Expression,
    #[serde(default)]
    pub binding: Option<String>,
    #[serde(default)]
    pub send_value: Option<Expression>,
    pub body: Vec<Statement>,
}
