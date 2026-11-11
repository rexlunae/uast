use crate::{ErrorKind, Value};
use std::fmt;

/// A raised exception, unwinding until a handler takes it.
#[derive(Clone)]
pub struct Exception {
    /// What the program raised, or what the host made of an evaluator error.
    pub value: Value,
    /// The kind, when the evaluator or a host function raised it.
    pub kind: Option<ErrorKind>,
    /// A description for whoever runs the program.
    pub message: String,
}

impl Exception {
    /// An exception the program raised itself.
    pub fn raised(value: Value) -> Self {
        let message = format!("{value:?}");
        Self {
            value,
            kind: None,
            message,
        }
    }
}

impl fmt::Debug for Exception {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

impl fmt::Display for Exception {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            Some(kind) => write!(f, "{kind}: {}", self.message),
            None => write!(f, "raised {}", self.message),
        }
    }
}

impl std::error::Error for Exception {}
