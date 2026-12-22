use crate::{ErrorKind, Scope, Value};
use std::fmt;
use std::rc::Rc;
use uast_semantic::ValueType;

/// A raised exception, unwinding until a handler takes it.
#[derive(Clone)]
pub struct Exception {
    /// What the program raised, or what the host made of an evaluator error.
    pub value: Value,
    /// The semantic type of a typed exception ([`uast_semantic::Statement::TypedRaise`]),
    /// when known.
    pub value_type: Option<ValueType>,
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
            value_type: None,
            kind: None,
            message,
            trace: vec![],
            open: true,
        }
    }

    /// A typed exception the program raised with a known semantic type.
    pub fn raised_typed(value: Value, value_type: ValueType) -> Self {
        let message = format!("{value:?}");
        Self {
            value,
            value_type: Some(value_type),
            kind: None,
            message,
            trace: vec![],
            open: true,
        }
    }

    /// The program ending where it is with `status`
    /// ([`ErrorKind::Ended`]): it passes every handler and `finally` body
    /// on its way out.
    pub fn ended(status: i128) -> Self {
        Self {
            value: Value::Int(status),
            value_type: None,
            kind: Some(ErrorKind::Ended),
            message: format!("ended with status {status}"),
            trace: vec![],
            open: true,
        }
    }

    /// Whether this is the program ending where it is, which nothing
    /// handles.
    pub fn ends(&self) -> bool {
        self.kind == Some(ErrorKind::Ended)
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
