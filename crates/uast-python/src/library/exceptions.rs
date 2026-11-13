//! Python's built-in exception classes.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use uast_eval::{Class, ErrorKind, Interpreter, Map, Object, Value};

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
    ("MemoryError", "Exception"),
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
    ("SyntaxError", "Exception"),
    ("IndentationError", "SyntaxError"),
    ("TabError", "IndentationError"),
    ("TypeError", "Exception"),
    ("ValueError", "Exception"),
    ("UnicodeError", "ValueError"),
    ("UnicodeDecodeError", "UnicodeError"),
    ("UnicodeEncodeError", "UnicodeError"),
    ("Warning", "Exception"),
    ("DeprecationWarning", "Warning"),
    ("UserWarning", "Warning"),
    ("PendingDeprecationWarning", "Warning"),
    ("RuntimeWarning", "Warning"),
    ("SyntaxWarning", "Warning"),
    ("FutureWarning", "Warning"),
    ("ImportWarning", "Warning"),
    ("UnicodeWarning", "Warning"),
    ("BytesWarning", "Warning"),
    ("ResourceWarning", "Warning"),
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
                // Tracebacks are not objects here; one set is dropped.
                members.insert_str(
                    "with_traceback",
                    uast_eval::Native::method("with_traceback", |_, a| {
                        Ok(a.positional.first().cloned().unwrap_or(Value::None))
                    }),
                );
                members.insert_str("__traceback__", Value::None);
                // What it was raised from or while handling, when not set.
                members.insert_str("__cause__", Value::None);
                members.insert_str("__context__", Value::None);
                members.insert_str("__suppress_context__", Value::Bool(false));
                members.insert_str(
                    "__init__",
                    uast_eval::Native::method("__init__", |_, a| {
                        if let Some(Value::Object(o)) = a.positional.first() {
                            let args = Value::tuple(a.positional[1..].to_vec());
                            o.fields.borrow_mut().insert_str("args", args);
                            if stops(&o.class) {
                                let value = a.positional.get(1).cloned().unwrap_or(Value::None);
                                o.fields.borrow_mut().insert_str("value", value);
                            }
                            if os_error(&o.class) {
                                os_fields(&mut o.fields.borrow_mut(), &a.positional[1..]);
                            }
                            if exits(&o.class) {
                                let code = exit_code(&a.positional[1..]);
                                o.fields.borrow_mut().insert_str("code", code);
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
            ErrorKind::Memory => "MemoryError",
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
        if stops(class) {
            fields.insert_str("value", args.first().cloned().unwrap_or(Value::None));
        }
        if os_error(class) {
            os_fields(&mut fields, &args);
        }
        if exits(class) {
            fields.insert_str("code", exit_code(&args));
        }
        fields.insert_str("args", Value::tuple(args));
        Value::Object(Rc::new(Object {
            class: class.clone(),
            fields: Rc::new(RefCell::new(fields)),
            hash: Default::default(),
        }))
    }
}

/// Whether `class` is StopIteration or derives from it, whose objects
/// carry the value a generator returned.
/// Whether `class` is OSError or derives from it.
fn os_error(class: &Class) -> bool {
    &*class.name == "OSError" || class.bases.iter().any(|b| os_error(b))
}

/// What an OSError made from `args` has: `OSError(errno, strerror,
/// filename, winerror, filename2)` sets them all, fewer arguments none.
fn os_fields(fields: &mut Map, args: &[Value]) {
    let given = args.len() >= 2;
    let at = |n: usize| {
        if given {
            args.get(n).cloned().unwrap_or(Value::None)
        } else {
            Value::None
        }
    };
    fields.insert_str("errno", at(0));
    fields.insert_str("strerror", at(1));
    fields.insert_str("filename", at(2));
    fields.insert_str("filename2", at(4));
}

/// Whether `class` is SystemExit or derives from it.
fn exits(class: &Class) -> bool {
    &*class.name == "SystemExit" || class.bases.iter().any(|b| exits(b))
}

/// A SystemExit's `code`: nothing given is `None`, one argument is that
/// argument, more are all of them.
fn exit_code(args: &[Value]) -> Value {
    match args {
        [] => Value::None,
        [code] => code.clone(),
        more => Value::tuple(more.to_vec()),
    }
}

fn stops(class: &Class) -> bool {
    &*class.name == "StopIteration" || class.bases.iter().any(|b| stops(b))
}

/// Whether the exception `value` is a LookupError (a KeyError or an
/// IndexError, or one derived from them).
pub(crate) fn is_lookup_error(i: &mut uast_eval::Interpreter, value: &Value) -> bool {
    match (value, i.host().global("LookupError")) {
        (Value::Object(o), Some(Value::Class(c))) => o.class.derives(&c),
        _ => false,
    }
}

/// The traceback of the exception being handled, as Python's traceback
/// objects: the outermost call first, each `tb_next` the call it made,
/// with each one's file and line.
pub(crate) fn traceback(i: &mut Interpreter) -> Value {
    let Some(trace) = i.handled_exception().map(|e| e.trace.clone()) else {
        return Value::None;
    };
    let traceback_class = crate::library::builtins::plain_class(i, "traceback");
    let frame_class = crate::library::builtins::plain_class(i, "frame");
    let code_class = crate::library::builtins::plain_class(i, "code");
    let (Value::Class(traceback_class), Value::Class(frame_class), Value::Class(code_class)) =
        (traceback_class, frame_class, code_class)
    else {
        return Value::None;
    };
    let object = |class: &Rc<Class>, fields: Map| {
        Value::Object(Rc::new(Object {
            class: class.clone(),
            fields: Rc::new(RefCell::new(fields)),
            hash: Default::default(),
        }))
    };
    let mut next = Value::None;
    // The trace is innermost first: the chain is built from the inside out.
    for (file, offset) in trace {
        let file = file.map(|f| f.to_string()).unwrap_or_default();
        let line = i
            .host_as::<crate::library::python_host::PythonHost>()
            .map_or(0, |h| h.line_of(&file, offset)) as i128;
        let mut code = Map::new();
        code.insert_str("co_filename", Value::str(&file));
        code.insert_str("co_name", Value::str("<unknown>"));
        let mut frame = Map::new();
        frame.insert_str("f_code", object(&code_class, code));
        frame.insert_str("f_globals", Value::map(Map::new()));
        frame.insert_str("f_locals", Value::map(Map::new()));
        frame.insert_str("f_lineno", Value::Int(line));
        let mut tb = Map::new();
        tb.insert_str("tb_frame", object(&frame_class, frame));
        tb.insert_str("tb_lineno", Value::Int(line));
        tb.insert_str("tb_lasti", Value::Int(-1));
        tb.insert_str("tb_next", next);
        next = object(&traceback_class, tb);
    }
    next
}
