//! The `sys` module.

use crate::library::builtins::raise;
use crate::library::file_methods::stream;
use crate::library::helpers::native;
use crate::library::modules::module_of;
use crate::library::named_tuples::Shape;
use crate::library::python_host::PythonHost;
use uast_eval::{Map, Value};

/// The Python version the library follows.
pub(crate) const VERSION: (i128, i128, i128) = (3, 12, 0);

pub(crate) fn module(host: &mut PythonHost) -> Map {
    let (major, minor, micro) = VERSION;
    // The standard streams, also kept as `__stdout__` and the like.
    let (stdin, stdout, stderr) = (stream(0), stream(1), stream(2));
    let platform = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };
    let version_info = host.named.make(
        vec![
            Value::Int(major),
            Value::Int(minor),
            Value::Int(micro),
            Value::str("final"),
            Value::Int(0),
        ],
        std::rc::Rc::new(Shape::new(
            "sys.version_info",
            &["major", "minor", "micro", "releaselevel", "serial"],
        )),
        None,
    );
    // What a script last set as its recursion limit, CPython's 1000 at the
    // start. Calls here are bounded by the host's own stack, not by this
    // number, so it is kept only to be read back.
    let limit = std::rc::Rc::new(std::cell::Cell::new(1000i128));
    let set_limit = limit.clone();
    module_of(
        "sys",
        vec![
            (
                "getrecursionlimit",
                native("getrecursionlimit", move |i, a| {
                    let given = a.positional.len() + a.keywords.len();
                    if given > 0 {
                        return Err(raise(
                            i,
                            "TypeError",
                            vec![Value::str(format!(
                                "sys.getrecursionlimit() takes no arguments ({given} given)"
                            ))],
                        ));
                    }
                    Ok(Value::Int(limit.get()))
                }),
            ),
            (
                "setrecursionlimit",
                native("setrecursionlimit", move |i, a| {
                    if !a.keywords.is_empty() {
                        return Err(raise(
                            i,
                            "TypeError",
                            vec![Value::str(
                                "sys.setrecursionlimit() takes no keyword arguments",
                            )],
                        ));
                    }
                    if a.positional.len() != 1 {
                        let given = a.positional.len();
                        return Err(raise(
                            i,
                            "TypeError",
                            vec![Value::str(format!(
                                "sys.setrecursionlimit() takes exactly one argument ({given} given)"
                            ))],
                        ));
                    }
                    let n = index(i, &a.positional[0])?;
                    if n > i128::from(i32::MAX) {
                        return Err(raise(
                            i,
                            "OverflowError",
                            vec![Value::str("Python int too large to convert to C int")],
                        ));
                    }
                    if n < 1 {
                        return Err(raise(
                            i,
                            "ValueError",
                            vec![Value::str(
                                "recursion limit must be greater or equal than 1",
                            )],
                        ));
                    }
                    set_limit.set(n);
                    Ok(Value::None)
                }),
            ),
            (
                "argv",
                Value::list(host.argv.iter().map(Value::str).collect()),
            ),
            ("path", Value::List(host.path.clone())),
            ("platform", Value::str(platform)),
            ("version_info", version_info),
            ("version", Value::str(format!("{major}.{minor}.{micro}"))),
            (
                "hexversion",
                Value::Int((major << 24) | (minor << 16) | (micro << 8) | 0xf0),
            ),
            ("executable", Value::str("python3")),
            ("maxsize", Value::Int(i128::from(i64::MAX))),
            // No audit hooks are installed, so an audit event goes nowhere.
            (
                "audit",
                crate::library::helpers::native("audit", |_, _| Ok(Value::None)),
            ),
            (
                "exc_info",
                crate::library::helpers::native("exc_info", |i, _| {
                    Ok(match i.handled() {
                        Some(e) => {
                            let kind = crate::library::builtins::type_of(i, &e);
                            let trace = crate::library::exceptions::traceback(i);
                            Value::tuple(vec![kind, e, trace])
                        }
                        None => Value::tuple(vec![Value::None, Value::None, Value::None]),
                    })
                }),
            ),
            (
                "exception",
                crate::library::helpers::native("exception", |i, _| {
                    Ok(i.handled().unwrap_or(Value::None))
                }),
            ),
            // Strings are values here; interning one changes nothing.
            (
                "intern",
                crate::library::helpers::native("intern", |i, a| {
                    crate::library::helpers::arg(i, &a, 0, "string")
                }),
            ),
            (
                "byteorder",
                Value::str(if cfg!(target_endian = "little") {
                    "little"
                } else {
                    "big"
                }),
            ),
            ("modules", Value::Map(host.modules.clone())),
            ("stdin", stdin.clone()),
            ("stdout", stdout.clone()),
            ("stderr", stderr.clone()),
            ("__stdin__", stdin),
            ("__stdout__", stdout),
            ("__stderr__", stderr),
            ("dont_write_bytecode", Value::Bool(true)),
            (
                "exit",
                native("exit", |i, a| {
                    let code = a.positional.first().cloned().unwrap_or(Value::None);
                    Err(raise(i, "SystemExit", vec![code]))
                }),
            ),
            (
                "getdefaultencoding",
                native("getdefaultencoding", |_, _| Ok(Value::str("utf-8"))),
            ),
            (
                "getfilesystemencoding",
                native("getfilesystemencoding", |_, _| Ok(Value::str("utf-8"))),
            ),
        ],
    )
}

/// A value as a whole number the way CPython takes an index: an int, a
/// bool, an object of a class deriving from int, or an object whose
/// `__index__` gives an int.
fn index(i: &mut uast_eval::Interpreter, v: &Value) -> Result<i128, uast_eval::Exception> {
    match v {
        Value::Int(n) => return Ok(*n),
        Value::Bool(b) => return Ok(i128::from(*b)),
        _ => {}
    }
    if let Value::Object(o) = v {
        // An object of a class deriving from int is the int it keeps.
        let int_class = matches!(
            o.class.member("$builtin"),
            Some(Value::Native(n)) if &*n.name == "int"
        );
        if int_class && let Some(inner @ (Value::Int(_) | Value::Bool(_))) = i.host().unwrap(v) {
            return index(i, &inner);
        }
        // `__index__` is looked up on the class, as Python's special
        // methods are, never on the object itself.
        if let Some(method) = o.class.member("__index__") {
            let got = i.call(&method, uast_eval::Arguments::new(vec![v.clone()]))?;
            return match got {
                Value::Int(n) => Ok(n),
                Value::Bool(b) => Ok(i128::from(b)),
                other => {
                    let name = class_name(i, &other);
                    Err(raise(
                        i,
                        "TypeError",
                        vec![Value::str(format!(
                            "__index__ returned non-int (type {name})"
                        ))],
                    ))
                }
            };
        }
    }
    let name = class_name(i, v);
    Err(raise(
        i,
        "TypeError",
        vec![Value::str(format!(
            "'{name}' object cannot be interpreted as an integer"
        ))],
    ))
}

fn class_name(i: &mut uast_eval::Interpreter, v: &Value) -> String {
    let kind = crate::library::builtins::type_of(i, v);
    match i.member(&kind, "__name__") {
        Ok(Value::Str(name)) => name.to_string(),
        _ => v.kind_name().to_string(),
    }
}
