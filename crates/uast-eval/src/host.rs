use crate::{ErrorKind, ModuleSource, Value};
use std::any::Any;
use uast_semantic::BinaryOp;

/// What a language and the outside world supply to a running program.
///
/// The evaluator itself knows only the semantic IR. Everything that differs
/// between languages (built-in functions, the methods of strings and lists,
/// operators beyond arithmetic, how values print, what exceptions are) and
/// everything outside the program (files, the environment, modules) comes
/// from the host.
pub trait Host: Any {
    /// A name bound by the language rather than the program (a built-in
    /// function such as `len`).
    fn global(&mut self, name: &str) -> Option<Value> {
        let _ = name;
        None
    }

    /// The module named `module`, or `None` when there is none of that name.
    fn import(&mut self, module: &str) -> Result<Option<ModuleSource>, String> {
        let _ = module;
        Ok(None)
    }

    /// A member of a value that the language gives it (`append` of a list,
    /// `split` of a string), usually a native function bound to the value.
    /// Members of objects, classes and maps' keys are found first.
    fn member(&mut self, value: &Value, name: &str) -> Option<Value> {
        let _ = (value, name);
        None
    }

    /// `op` on values the evaluator has no meaning for (formatting a string
    /// with `%`, removing a list's elements with `-`), or `None` to report a
    /// type error.
    fn binary(
        &mut self,
        op: BinaryOp,
        left: &Value,
        right: &Value,
    ) -> Option<Result<Value, (ErrorKind, String)>> {
        let _ = (op, left, right);
        None
    }

    /// The elements of a value the evaluator cannot iterate itself.
    fn iterate(&mut self, value: &Value) -> Option<Vec<Value>> {
        let _ = value;
        None
    }

    /// The text of a value as the language shows it, or `None` for the
    /// evaluator's own rendering.
    fn display(&mut self, value: &Value) -> Option<String> {
        let _ = value;
        None
    }

    /// Writes one `Print` statement's line.
    fn print(&mut self, line: &str) {
        println!("{line}");
    }

    /// The value an evaluator error raises, which handlers match against:
    /// for Python, an object of the built-in exception class.
    fn exception(&mut self, kind: ErrorKind, message: &str) -> Value {
        Value::str(format!("{kind}: {message}"))
    }

    /// Whether the exception `value` is one the handler class `class` takes,
    /// when it is not an object of that class (a host's own exception values).
    fn matches(&mut self, value: &Value, class: &Value) -> bool {
        let _ = (value, class);
        false
    }
}

impl dyn Host {
    /// The host as its concrete type, for native functions that need its
    /// state.
    pub fn downcast_mut<T: Host>(&mut self) -> Option<&mut T> {
        (self as &mut dyn Any).downcast_mut()
    }
}
