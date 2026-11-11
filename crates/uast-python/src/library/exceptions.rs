//! Python's built-in exception classes.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use uast_eval::{Class, ErrorKind, Map, Object, Value};

/// The hierarchy: each class and its base.
const HIERARCHY: &[(&str, &str)] = &[
    ("BaseException", ""),
    ("SystemExit", "BaseException"),
    ("KeyboardInterrupt", "BaseException"),
    ("GeneratorExit", "BaseException"),
    ("Exception", "BaseException"),
    ("StopIteration", "Exception"),
    ("ArithmeticError", "Exception"),
    ("ZeroDivisionError", "ArithmeticError"),
    ("OverflowError", "ArithmeticError"),
    ("FloatingPointError", "ArithmeticError"),
    ("AssertionError", "Exception"),
    ("AttributeError", "Exception"),
    ("EOFError", "Exception"),
    ("ImportError", "Exception"),
    ("ModuleNotFoundError", "ImportError"),
    ("LookupError", "Exception"),
    ("IndexError", "LookupError"),
    ("KeyError", "LookupError"),
    ("NameError", "Exception"),
    ("UnboundLocalError", "NameError"),
    ("OSError", "Exception"),
    ("FileNotFoundError", "OSError"),
    ("FileExistsError", "OSError"),
    ("IsADirectoryError", "OSError"),
    ("NotADirectoryError", "OSError"),
    ("PermissionError", "OSError"),
    ("RuntimeError", "Exception"),
    ("NotImplementedError", "RuntimeError"),
    ("RecursionError", "RuntimeError"),
    ("TypeError", "Exception"),
    ("ValueError", "Exception"),
    ("UnicodeError", "ValueError"),
    ("UnicodeDecodeError", "UnicodeError"),
    ("UnicodeEncodeError", "UnicodeError"),
    ("Warning", "Exception"),
    ("DeprecationWarning", "Warning"),
    ("UserWarning", "Warning"),
];

/// The built-in exception classes by name.
pub(crate) struct Exceptions {
    pub classes: HashMap<&'static str, Rc<Class>>,
}

impl Exceptions {
    pub fn new() -> Self {
        let mut classes: HashMap<&'static str, Rc<Class>> = HashMap::new();
        for &(name, base) in HIERARCHY {
            let mut members = Map::new();
            if base.is_empty() {
                members.insert_str("$exception", Value::Bool(true));
                members.insert_str(
                    "__init__",
                    uast_eval::Native::method("__init__", |_, a| {
                        if let Some(Value::Object(o)) = a.positional.first() {
                            let args = Value::tuple(a.positional[1..].to_vec());
                            o.fields.borrow_mut().insert_str("args", args);
                            if a.positional.len() >= 3 {
                                // OSError(errno, strerror)
                                o.fields
                                    .borrow_mut()
                                    .insert_str("errno", a.positional[1].clone());
                                o.fields
                                    .borrow_mut()
                                    .insert_str("strerror", a.positional[2].clone());
                            }
                        }
                        Ok(Value::None)
                    }),
                );
            }
            let bases = classes.get(base).cloned().into_iter().collect();
            classes.insert(
                name,
                Rc::new(Class {
                    name: Rc::from(name),
                    bases,
                    members: RefCell::new(members),
                    constructor: Rc::from("__init__"),
                }),
            );
        }
        // Old names for OSError.
        let os = classes["OSError"].clone();
        classes.insert("IOError", os.clone());
        classes.insert("EnvironmentError", os);
        Self { classes }
    }

    /// The class an evaluator error of `kind` raises.
    pub fn of(&self, kind: ErrorKind) -> &Rc<Class> {
        let name = match kind {
            ErrorKind::Type => "TypeError",
            ErrorKind::Value => "ValueError",
            ErrorKind::Name => "NameError",
            ErrorKind::Unbound => "UnboundLocalError",
            ErrorKind::Attribute => "AttributeError",
            ErrorKind::Key => "KeyError",
            ErrorKind::Index => "IndexError",
            ErrorKind::ZeroDivision => "ZeroDivisionError",
            ErrorKind::Overflow => "OverflowError",
            ErrorKind::Assertion => "AssertionError",
            ErrorKind::Import => "ModuleNotFoundError",
            ErrorKind::NotFound => "FileNotFoundError",
            ErrorKind::Os => "OSError",
            ErrorKind::Unsupported => "NotImplementedError",
            ErrorKind::Runtime => "RuntimeError",
        };
        &self.classes[name]
    }

    /// An object of `class` with `args`, made without running Python code.
    pub fn make(class: &Rc<Class>, args: Vec<Value>) -> Value {
        let mut fields = Map::new();
        fields.insert_str("args", Value::tuple(args));
        Value::Object(Rc::new(Object {
            class: class.clone(),
            fields: Rc::new(RefCell::new(fields)),
        }))
    }
}
