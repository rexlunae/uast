//! Python's built-in exception classes.

use crate::library::exception_family::ExceptionFamily;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use uast_eval::{Arguments, Class, ErrorKind, Exception, Interpreter, Map, Object, Value};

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
    ("BufferError", "Exception"),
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
    ("BlockingIOError", "OSError"),
    ("ChildProcessError", "OSError"),
    ("ConnectionError", "OSError"),
    ("BrokenPipeError", "ConnectionError"),
    ("ConnectionAbortedError", "ConnectionError"),
    ("ConnectionRefusedError", "ConnectionError"),
    ("ConnectionResetError", "ConnectionError"),
    ("FileNotFoundError", "OSError"),
    ("FileExistsError", "OSError"),
    ("InterruptedError", "OSError"),
    ("IsADirectoryError", "OSError"),
    ("NotADirectoryError", "OSError"),
    ("PermissionError", "OSError"),
    ("ProcessLookupError", "OSError"),
    ("TimeoutError", "OSError"),
    ("ReferenceError", "Exception"),
    ("RuntimeError", "Exception"),
    ("NotImplementedError", "RuntimeError"),
    ("PythonFinalizationError", "RuntimeError"),
    ("RecursionError", "RuntimeError"),
    ("StopAsyncIteration", "Exception"),
    ("SyntaxError", "Exception"),
    ("IndentationError", "SyntaxError"),
    ("TabError", "IndentationError"),
    ("SystemError", "Exception"),
    ("TypeError", "Exception"),
    ("ValueError", "Exception"),
    ("UnicodeError", "ValueError"),
    ("UnicodeDecodeError", "UnicodeError"),
    ("UnicodeEncodeError", "UnicodeError"),
    ("UnicodeTranslateError", "UnicodeError"),
    ("Warning", "Exception"),
    ("DeprecationWarning", "Warning"),
    ("EncodingWarning", "Warning"),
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

/// The classes with no `__new__` of their own in CPython beside those
/// deriving from OSError: their objects are made by their base's.
const MADE_BY_BASE: &[&str] = &[
    "AttributeError",
    "ImportError",
    "IndentationError",
    "KeyError",
    "ModuleNotFoundError",
    "NameError",
    "StopIteration",
    "SyntaxError",
    "SystemExit",
    "TabError",
    "UnboundLocalError",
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
            if let Some(family) = ExceptionFamily::started_by(name) {
                members.insert_str(ExceptionFamily::MARK, family.mark());
            }
            if base.is_empty() {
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
            }
            // What an error was not given reads as `None`.
            if name == "OSError" {
                for unset in ["errno", "strerror", "filename", "filename2"] {
                    members.insert_str(unset, Value::None);
                }
            }
            if let Some(family) = ExceptionFamily::started_by(name) {
                for unset in family.named() {
                    members.insert_str(unset, Value::None);
                }
                if family == ExceptionFamily::Import {
                    members.insert_str("msg", Value::None);
                }
            }
            let bases = classes.get(base).cloned().into_iter().collect();
            classes.insert(
                name,
                Rc::new(Class {
                    name: Rc::from(name),
                    bases,
                    members: RefCell::new(members),
                    constructor: Rc::from("__init__"),
                    resolution: Default::default(),
                }),
            );
        }
        // A class makes the objects of its own subclasses, an OSError's in
        // its own way; some leave it to their base. Each knows itself and
        // not its name, which another class can have too.
        for &(name, base) in HIERARCHY {
            let inherited = classes.get(base).is_some_and(|base| os_error(base));
            if inherited || MADE_BY_BASE.contains(&name) {
                continue;
            }
            let class = &classes[name];
            let owner = Rc::downgrade(class);
            let maker = uast_eval::Native::value("__new__", move |i, a| match owner.upgrade() {
                Some(owner) => made_by(i, a, &owner),
                None => Err(i.error(ErrorKind::Runtime, "an exception class is gone")),
            });
            class.members.borrow_mut().insert_str("__new__", maker);
        }
        // Each class has an `__init__` of its own, as in CPython, which
        // takes that class's objects and is the initializer it is whatever
        // object it is called on: one that sets the arguments, or its
        // family's, which sets what such an exception holds besides.
        for &(name, _) in HIERARCHY {
            let class = &classes[name];
            let owner = Rc::downgrade(class);
            let initializer =
                uast_eval::Native::method("__init__", move |i, a| match owner.upgrade() {
                    Some(owner) => initialized_by(i, &a, &owner),
                    None => Err(i.error(ErrorKind::Runtime, "an exception class is gone")),
                });
            class
                .members
                .borrow_mut()
                .insert_str("__init__", initializer);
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
            ErrorKind::Exit | ErrorKind::Ended => "SystemExit",
        };
        &self.classes[name]
    }

    /// An object of `class` with `args`, made without running Python code.
    pub fn make(class: &Rc<Class>, args: Vec<Value>) -> Value {
        let mut fields = Map::new();
        if stops(class) {
            fields.insert_str("value", args.first().cloned().unwrap_or(Value::None));
        }
        if exits(class) {
            fields.insert_str("code", exit_code(&args));
        }
        if ExceptionFamily::of(class) == Some(ExceptionFamily::Import) {
            fields.insert_str("msg", message(&args));
        }
        let parts = ExceptionFamily::of(class).map_or(&[][..], ExceptionFamily::unicode_fields);
        if !parts.is_empty() && parts.len() == args.len() {
            for (&name, value) in parts.iter().zip(&args) {
                fields.insert_str(name, value.clone());
            }
        }
        let kept = match os_error(class) {
            true => os_fields(&mut fields, class, &args).to_vec(),
            false => args,
        };
        fields.insert_str("args", Value::tuple(kept));
        Value::Object(Rc::new(Object {
            class: class.clone(),
            fields: Rc::new(RefCell::new(fields)),
            hash: Default::default(),
            keyed_as: Default::default(),
            host_state: Default::default(),
        }))
    }
}

/// `owner.__init__(self, *args, **named)` of the built-in exception class
/// `owner`: the initializer that class has, whatever class `self` is of.
/// That of a class whose objects hold their arguments only sets those and
/// nothing else `self` holds; that of a class whose objects hold more
/// sets that too, from what it is given now.
fn initialized_by(
    i: &mut Interpreter,
    a: &Arguments,
    owner: &Rc<Class>,
) -> Result<Value, Exception> {
    let by = &owner.name;
    let object = match a.positional.first() {
        Some(Value::Object(object)) if object.class.derives(owner) => object,
        Some(other) => {
            let kind = match other {
                Value::Object(object) => object.class.name.to_string(),
                other => crate::library::sys_module::class_name(i, other),
            };
            let message =
                format!("descriptor '__init__' requires a '{by}' object but received a '{kind}'");
            return Err(i.error(ErrorKind::Type, &message));
        }
        None => {
            let message = format!("descriptor '__init__' of '{by}' object needs an argument");
            return Err(i.error(ErrorKind::Type, &message));
        }
    };
    let args = &a.positional[1..];
    let family = ExceptionFamily::of(owner).unwrap_or(ExceptionFamily::Plain);
    if family.constructor().is_some() {
        // CPython sets the arguments before it reads the names, so one
        // that refuses a name has its new arguments all the same.
        let kept = Value::tuple(args.to_vec());
        object.fields.borrow_mut().insert_str("args", kept);
        named_fields(i, object, a, family)?;
        return Ok(Value::None);
    }
    // An OSError is made whole by `__new__`, and its `__init__` does
    // nothing at all, but for a class with a constructor of its own, which
    // `__new__` leaves the arguments to.
    let own = matches!(object.class.member("__init__"), Some(Value::Function(_)));
    if family.os() && !own {
        return Ok(Value::None);
    }
    if !a.keywords.is_empty() {
        let message = format!("{}() takes no keyword arguments", object.class.name);
        return Err(i.error(ErrorKind::Type, &message));
    }
    let mut fields = object.fields.borrow_mut();
    let kept = match family.os() {
        true => os_fields(&mut fields, &object.class, args),
        false => args,
    };
    fields.insert_str("args", Value::tuple(kept.to_vec()));
    match family {
        ExceptionFamily::Stop => {
            fields.insert_str("value", args.first().cloned().unwrap_or(Value::None));
        }
        // Given nothing, a SystemExit keeps the code it has.
        ExceptionFamily::Exit if !args.is_empty() => {
            fields.insert_str("code", exit_code(args));
        }
        // A Unicode error is given what it is about and holds each part by
        // name. (One the interpreter raises itself with a message alone is
        // made without this initializer.)
        family if !family.unicode_fields().is_empty() => {
            // Checking the parts may ask the program (an index, a buffer),
            // and the object may be among them: nothing of it is held.
            // As in CPython, what it held besides its positions is let go
            // before the new parts are checked, and stays so if they fail.
            for held in ["encoding", "object", "reason"] {
                fields.insert_str(held, Value::None);
            }
            drop(fields);
            let wanted = family.unicode_fields().len();
            if args.len() != wanted {
                let message = format!(
                    "function takes exactly {wanted} arguments ({} given)",
                    args.len()
                );
                return Err(i.error(ErrorKind::Type, &message));
            }
            let parts = unicode_parts(i, object, family, args)?;
            let mut fields = object.fields.borrow_mut();
            for (&name, value) in family.unicode_fields().iter().zip(parts) {
                fields.insert_str(name, value);
            }
        }
        _ => {}
    }
    Ok(Value::None)
}

/// The parts a Unicode error of `family` is given, checked as CPython
/// checks them: text where text is asked, integers for the positions, and
/// for a decode error bytes (kept as given, a subclass's object too) or a
/// buffer, kept as the bytes it holds now.
fn unicode_parts(
    i: &mut Interpreter,
    error: &Object,
    family: ExceptionFamily,
    args: &[Value],
) -> Result<Vec<Value>, Exception> {
    let names = family.unicode_fields();
    let mut parts = Vec::with_capacity(args.len());
    // In CPython's order: each argument read in turn, the positions set on
    // the error as they are read (so a later refusal leaves them set), and
    // a decode error's bytes taken last.
    for (at, (&name, given)) in names.iter().zip(args).enumerate() {
        let position = at + 1;
        let is_text = |i: &mut Interpreter, v: &Value| {
            matches!(v, Value::Str(_)) || matches!(i.host().unwrap(v), Some(Value::Str(_)))
        };
        let part = match name {
            "start" | "end" => {
                let index = Value::Int(crate::library::sys_module::index(i, given)?);
                error.fields.borrow_mut().insert_str(name, index.clone());
                index
            }
            "object" if family == ExceptionFamily::UnicodeDecode => given.clone(),
            _ if is_text(i, given) => given.clone(),
            _ => {
                let kind = crate::library::sys_module::class_name(i, given);
                let message = format!("argument {position} must be str, not {kind}");
                return Err(i.error(ErrorKind::Type, &message));
            }
        };
        parts.push(part);
    }
    if family == ExceptionFamily::UnicodeDecode {
        let given = parts[1].clone();
        let wraps_bytes = matches!(given, Value::Bytes(_))
            || matches!(i.host().unwrap(&given), Some(Value::Bytes(_)));
        if !wraps_bytes {
            let bytes = crate::library::bytes_methods::bytes_required(i, &given)?;
            parts[1] = Value::Bytes(bytes);
        }
    }
    Ok(parts)
}

/// Sets what the initializer of `family`, one that holds something by
/// name, was given for `object` by name: an ImportError's `name`, `path`
/// and `name_from`, a NameError's `name`, an AttributeError's `name` and
/// `obj`, each `None` when it was not given, whatever the object held
/// before. Any other name is refused, and the object then keeps what it
/// held by name.
fn named_fields(
    i: &mut Interpreter,
    object: &Object,
    a: &Arguments,
    family: ExceptionFamily,
) -> Result<(), Exception> {
    if let Some((name, _)) = a
        .keywords
        .iter()
        .find(|(name, _)| !family.named().contains(&&**name))
    {
        let by = family.constructor().unwrap_or(&object.class.name);
        let message = format!("{by}() got an unexpected keyword argument '{name}'");
        return Err(i.error(ErrorKind::Type, &message));
    }
    let mut fields = object.fields.borrow_mut();
    for &held in family.named() {
        let given = a.keywords.iter().find(|(name, _)| &**name == held);
        fields.insert_str(held, given.map_or(Value::None, |(_, value)| value.clone()));
    }
    if family == ExceptionFamily::Import {
        fields.insert_str("msg", message(&a.positional[1..]));
    }
    Ok(())
}

/// An ImportError's `msg`: its one argument when it was given just one,
/// and `None` otherwise.
fn message(args: &[Value]) -> Value {
    match args {
        [message] => message.clone(),
        _ => Value::None,
    }
}

/// Whether `class` is OSError or derives from it.
pub(crate) fn os_error(class: &Class) -> bool {
    ExceptionFamily::of(class).is_some_and(ExceptionFamily::os)
}

/// What an OSError of `class` made from `args` has, and the `args` it
/// keeps: two to five arguments are `OSError(errno, strerror, filename,
/// winerror, filename2)`, and any other number sets nothing. Only with a
/// file name is there a second one, and only then are the first two
/// arguments all it keeps. What is not set is the class's `None`, so that
/// an error shows its number and message when it has been given them and
/// not by what its `args` are at the time.
fn os_fields<'a>(fields: &mut Map, class: &Class, args: &'a [Value]) -> &'a [Value] {
    if !(2..=5).contains(&args.len()) {
        return args;
    }
    fields.insert_str("errno", args[0].clone());
    fields.insert_str("strerror", args[1].clone());
    // The class itself, and no class deriving from it.
    let blocking = ExceptionFamily::started(class) == Some(ExceptionFamily::Blocking);
    match args.get(2) {
        None | Some(Value::None) => args,
        // A BlockingIOError's third argument, when a number, is how many
        // characters were written before it would block.
        Some(Value::Int(written)) if blocking => {
            fields.insert_str("characters_written", Value::Int(*written));
            args
        }
        Some(Value::Bool(written)) if blocking => {
            fields.insert_str("characters_written", Value::Int(i128::from(*written)));
            args
        }
        Some(filename) => {
            fields.insert_str("filename", filename.clone());
            if let Some(other) = args.get(4).filter(|other| !matches!(other, Value::None)) {
                fields.insert_str("filename2", other.clone());
            }
            &args[..2]
        }
    }
}

/// The class `OSError(errno, ...)` makes for an error number, by the
/// number's name in `errno`: CPython's own table.
const BY_ERROR_NUMBER: &[(&str, &str)] = &[
    ("EAGAIN", "BlockingIOError"),
    ("EALREADY", "BlockingIOError"),
    ("EINPROGRESS", "BlockingIOError"),
    ("EPIPE", "BrokenPipeError"),
    ("ESHUTDOWN", "BrokenPipeError"),
    ("ECHILD", "ChildProcessError"),
    ("ECONNABORTED", "ConnectionAbortedError"),
    ("ECONNREFUSED", "ConnectionRefusedError"),
    ("ECONNRESET", "ConnectionResetError"),
    ("EEXIST", "FileExistsError"),
    ("ENOENT", "FileNotFoundError"),
    ("EISDIR", "IsADirectoryError"),
    ("ENOTDIR", "NotADirectoryError"),
    ("EINTR", "InterruptedError"),
    ("EACCES", "PermissionError"),
    ("EPERM", "PermissionError"),
    ("ESRCH", "ProcessLookupError"),
    ("ETIMEDOUT", "TimeoutError"),
];

/// The name of the class of `OSError(*args)`: the one for its error
/// number when two to five arguments give one that has a class.
fn os_class(args: &[Value]) -> &'static str {
    let number = match args {
        [Value::Int(number), ..] if (2..=5).contains(&args.len()) => *number,
        _ => return "OSError",
    };
    let named = |name: &str| {
        crate::library::small_modules::ERROR_NUMBERS
            .iter()
            .any(|&(known, code)| known == name && code == number)
    };
    BY_ERROR_NUMBER
        .iter()
        .find(|(name, _)| named(name))
        .map_or("OSError", |&(_, class)| class)
}

/// `owner.__new__(cls, *args)` of the built-in exception class `owner`:
/// an object of `cls`, which is `owner` or derives from it, that has the
/// arguments it was made with as its `args`, whatever its constructor
/// then does with them. An OSError is made by OSError, in its way, and by
/// no other class.
fn made_by(i: &mut Interpreter, a: Arguments, owner: &Rc<Class>) -> Result<Value, Exception> {
    let by = &owner.name;
    let class = match a.positional.first() {
        Some(Value::Class(class)) => class.clone(),
        Some(other) => {
            let kind = crate::library::sys_module::class_name(i, other);
            let message = format!("{by}.__new__(X): X is not a type object ({kind})");
            return Err(i.error(ErrorKind::Type, &message));
        }
        None => {
            let message = format!("{by}.__new__(): not enough arguments");
            return Err(i.error(ErrorKind::Type, &message));
        }
    };
    let name = &class.name;
    if !class.derives(owner) {
        let message = format!("{by}.__new__({name}): {name} is not a subtype of {by}");
        return Err(i.error(ErrorKind::Type, &message));
    }
    let os = os_error(owner);
    if os_error(&class) && !os {
        let message = format!("{by}.__new__({name}) is not safe, use {name}.__new__()");
        return Err(i.error(ErrorKind::Type, &message));
    }
    let args = &a.positional[1..];
    if os {
        // An OSError takes nothing by name, which the class asked for says
        // before the error's number picks another; a constructor of the
        // program's own is given what there is.
        if !a.keywords.is_empty() && !matches!(class.member("__init__"), Some(Value::Function(_))) {
            let message = format!("{name}() takes no keyword arguments");
            return Err(i.error(ErrorKind::Type, &message));
        }
        return Ok(os_made(i, &class, Rc::ptr_eq(&class, owner), args));
    }
    let made = i.allocate(&class);
    started(&made, args);
    Ok(made)
}

/// An object of the OSError class `class`, or, when that is OSError
/// `itself`, of the class its error number has. Its arguments are its
/// constructor's to keep: a class with a constructor of its own, which
/// does not pass them on, has none, and any other has what
/// `OSError(*args)` has from the start.
fn os_made(i: &mut Interpreter, class: &Rc<Class>, itself: bool, args: &[Value]) -> Value {
    let by_number = match itself {
        true => i.host().global(os_class(args)),
        false => None,
    };
    let made = match by_number {
        Some(Value::Class(by_number)) => i.allocate(&by_number),
        _ => i.allocate(class),
    };
    started(&made, &[]);
    if let Value::Object(object) = &made
        && !matches!(object.class.member("__init__"), Some(Value::Function(_)))
    {
        let mut fields = object.fields.borrow_mut();
        let kept = os_fields(&mut fields, &object.class, args).to_vec();
        fields.insert_str("args", Value::tuple(kept));
    }
    made
}

/// What the exception object `made` has before its constructor runs: its
/// `args`, and no value returned and no exit code yet.
fn started(made: &Value, args: &[Value]) {
    if let Value::Object(object) = made {
        let mut fields = object.fields.borrow_mut();
        fields.insert_str("args", Value::tuple(args.to_vec()));
        if stops(&object.class) {
            fields.insert_str("value", Value::None);
        }
        if exits(&object.class) {
            fields.insert_str("code", Value::None);
        }
    }
}

/// Whether `class` is SystemExit or derives from it.
fn exits(class: &Class) -> bool {
    ExceptionFamily::of(class) == Some(ExceptionFamily::Exit)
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

/// Whether `class` is StopIteration or derives from it, whose objects
/// carry the value a generator returned.
fn stops(class: &Class) -> bool {
    ExceptionFamily::of(class) == Some(ExceptionFamily::Stop)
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
            keyed_as: Default::default(),
            host_state: Default::default(),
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
