use crate::{ErrorKind, Scope, Value};
use std::fmt;
use std::rc::Rc;

/// A raised exception, unwinding until a handler takes it.
#[derive(Clone)]
pub struct Exception {
    /// What the program raised, or what the host made of an evaluator error.
    pub value: Value,
    /// The kind, when the evaluator or a host function raised it.
    pub kind: Option<ErrorKind>,
    /// A description for whoever runs the program.
    pub message: String,
    /// Where it was raised and each call it came up through, innermost
    /// first: the file of the module the code is in (when it has one) and
    /// the byte offset in it.
    pub trace: Vec<(Option<Rc<str>>, u64)>,
    /// Whether the next expression it leaves is where it came from: until
    /// one is noted, and again once it leaves a function.
    pub(crate) open: bool,
}

impl Exception {
    /// An exception the program raised itself.
    pub fn raised(value: Value) -> Self {
        let message = format!("{value:?}");
        Self {
            value,
            kind: None,
            message,
            trace: vec![],
            open: true,
        }
    }

    /// Notes byte `at` of the file of the module `scope` is in as the next
    /// place it came up through.
    pub(crate) fn note(&mut self, scope: &Scope, at: u64) {
        let file = match scope.outermost().lookup("__file__") {
            Some(Value::Str(file)) => Some(file),
            _ => None,
        };
        self.trace.push((file, at));
        self.open = false;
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
