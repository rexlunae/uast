use serde::{Deserialize, Serialize};
/// Numeric spellings are validated by Program::check; strings are decoded values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Literal {
    Integer(String),
    Float(String),
    Boolean(bool),
    String(String),
    Unit,
}
