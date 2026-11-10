use crate::DepsError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Declarative DEPS data. `Literal` preserves the condition semantics of `Str()`.
///
/// Serde writes the variant (`{"Literal": "x"}` beside `{"String": "x"}`), so a
/// value round-trips with its `Str()` identity; [`json`](Self::json) is the
/// plain, lossy form for reporting.
///
/// Values may nest to any depth: drop, clone, comparison, debug output and
/// [`json`](Self::json) grow the stack as needed or work iteratively.
#[derive(Eq, Serialize, Deserialize)]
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
    /// Plain JSON for reporting. Deep nesting grows the stack as needed.
    pub fn json(&self) -> Value {
        stacker::maybe_grow(RED_ZONE, STACK_GROWTH, || self.json_node())
    }

    fn json_node(&self) -> Value {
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

impl Drop for DepsValue {
    /// Dismantles nested lists and dictionaries iteratively, so dropping a
    /// deeply nested value cannot overflow the stack.
    fn drop(&mut self) {
        let mut pending = match self {
            Self::List(values) => std::mem::take(values),
            Self::Dict(values) => std::mem::take(values).into_values().collect(),
            _ => return,
        };
        while let Some(mut value) = pending.pop() {
            match &mut value {
                Self::List(values) => pending.append(values),
                Self::Dict(values) => pending.extend(std::mem::take(values).into_values()),
                _ => {}
            }
        }
    }
}

/// Stack kept free before recursing into a nested value, and each extension.
const RED_ZONE: usize = 64 * 1024;
const STACK_GROWTH: usize = 1024 * 1024;

impl Clone for DepsValue {
    fn clone(&self) -> Self {
        stacker::maybe_grow(RED_ZONE, STACK_GROWTH, || match self {
            Self::Null => Self::Null,
            Self::Bool(value) => Self::Bool(*value),
            Self::Integer(value) => Self::Integer(*value),
            Self::String(value) => Self::String(value.clone()),
            Self::Literal(value) => Self::Literal(value.clone()),
            Self::List(values) => Self::List(values.clone()),
            Self::Dict(values) => Self::Dict(values.clone()),
        })
    }
}

impl PartialEq for DepsValue {
    fn eq(&self, other: &Self) -> bool {
        stacker::maybe_grow(RED_ZONE, STACK_GROWTH, || match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Integer(a), Self::Integer(b)) => a == b,
            (Self::String(a), Self::String(b)) | (Self::Literal(a), Self::Literal(b)) => a == b,
            (Self::List(a), Self::List(b)) => a == b,
            (Self::Dict(a), Self::Dict(b)) => a == b,
            _ => false,
        })
    }
}

impl std::fmt::Debug for DepsValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        stacker::maybe_grow(RED_ZONE, STACK_GROWTH, || match self {
            Self::Null => f.write_str("Null"),
            Self::Bool(value) => f.debug_tuple("Bool").field(value).finish(),
            Self::Integer(value) => f.debug_tuple("Integer").field(value).finish(),
            Self::String(value) => f.debug_tuple("String").field(value).finish(),
            Self::Literal(value) => f.debug_tuple("Literal").field(value).finish(),
            Self::List(values) => f.debug_tuple("List").field(values).finish(),
            Self::Dict(values) => f.debug_tuple("Dict").field(values).finish(),
        })
    }
}
