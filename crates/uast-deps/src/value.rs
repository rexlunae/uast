use crate::DepsError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Declarative DEPS data. `Literal` preserves the condition semantics of `Str()`.
///
/// Serde writes the variant (`{"Literal": "x"}` beside `{"String": "x"}`), so a
/// value round-trips with its `Str()` identity; [`json`](Self::json) is the
/// plain, lossy form for reporting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DepsValue {
    Null,
    Bool(bool),
    Integer(i64),
    String(String),
    Literal(String),
    List(Vec<DepsValue>),
    Dict(BTreeMap<String, DepsValue>),
}

impl DepsValue {
    pub fn string(&self) -> Result<&str, DepsError> {
        match self {
            Self::String(value) | Self::Literal(value) => Ok(value),
            _ => Err(DepsError::new("expected string")),
        }
    }
    pub fn boolean(&self) -> Result<bool, DepsError> {
        match self {
            Self::Bool(value) => Ok(*value),
            _ => Err(DepsError::new(format!(
                "condition operand is not boolean: {self:?}"
            ))),
        }
    }
    pub fn dict(&self) -> Result<&BTreeMap<String, Self>, DepsError> {
        match self {
            Self::Dict(value) => Ok(value),
            _ => Err(DepsError::new("expected dictionary")),
        }
    }
    pub fn list(&self) -> Result<&[Self], DepsError> {
        match self {
            Self::List(value) => Ok(value),
            _ => Err(DepsError::new("expected list")),
        }
    }
    pub fn json(&self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Bool(value) => Value::Bool(*value),
            Self::Integer(value) => (*value).into(),
            Self::String(value) | Self::Literal(value) => value.clone().into(),
            Self::List(values) => values.iter().map(Self::json).collect(),
            Self::Dict(values) => Value::Object(
                values
                    .iter()
                    .map(|(key, value)| (key.clone(), value.json()))
                    .collect(),
            ),
        }
    }
}
