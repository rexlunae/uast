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
    module_of(
        "sys",
        vec![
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
