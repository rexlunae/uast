//! Why standard input's text could not be read.

use crate::library::exception_class::ExceptionClass;
use std::rc::Rc;

/// Why standard input's text could not be read, as the exception a read
/// raises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InputRefusal {
    /// Bytes that are not UTF-8, under strict errors (or a handler that
    /// cannot stand in for them here): what `UnicodeDecodeError` says.
    Undecodable(String),
    /// An error handler of a name Python does not know.
    UnknownHandler(Rc<str>),
    /// An error handler that only encodes (`xmlcharrefreplace`,
    /// `namereplace`).
    EncodeOnly,
}

impl InputRefusal {
    /// The class of the exception a read raises.
    pub(crate) fn class(&self) -> ExceptionClass {
        match self {
            InputRefusal::Undecodable(_) => ExceptionClass::UnicodeDecodeError,
            InputRefusal::UnknownHandler(_) => ExceptionClass::LookupError,
            InputRefusal::EncodeOnly => ExceptionClass::TypeError,
        }
    }

    /// What the exception says, as CPython says it.
    pub(crate) fn message(&self) -> String {
        match self {
            InputRefusal::Undecodable(message) => message.clone(),
            InputRefusal::UnknownHandler(name) => format!("unknown error handler name '{name}'"),
            InputRefusal::EncodeOnly => {
                "don't know how to handle UnicodeDecodeError in error callback".into()
            }
        }
    }
}
