//! Small native modules: `time`, `multiprocessing`, `platform`, `errno`,
//! `importlib`.

use crate::library::builtins::import_dotted;
use crate::library::helpers::{arg, fail, float, native, opt, text};
use crate::library::modules::{module_of, with_environment};
use uast_eval::{ErrorKind, Map, Value};

pub(crate) fn time() -> Map {
    let now = native("time", |i, _| {
        Ok(Value::Float(with_environment(i, |e| e.now())?))
    });
    module_of(
        "time",
        vec![
            ("time", now.clone()),
            ("monotonic", now.clone()),
            ("perf_counter", now.clone()),
            ("process_time", now),
            (
                "time_ns",
                native("time_ns", |i, _| {
                    let t = with_environment(i, |e| e.now())?;
                    Ok(Value::Int((t * 1e9) as i128))
                }),
            ),
            ("gmtime", native("gmtime", broken_down_time)),
            // Times are told in UTC: the environment has no time zone.
            ("localtime", native("localtime", broken_down_time)),
            ("timezone", Value::Int(0)),
            ("altzone", Value::Int(0)),
            ("daylight", Value::Int(0)),
            (
                "tzname",
                Value::tuple(vec![Value::str("UTC"), Value::str("UTC")]),
            ),
            // Waiting changes nothing a build file can see.
            (
                "sleep",
                native("sleep", |i, a| {
                    let seconds = arg(i, &a, 0, "seconds")?;
                    float(i, &seconds)?;
                    Ok(Value::None)
                }),
            ),
        ],
    )
}

/// `time.gmtime(seconds)`: the date and time `seconds` after the epoch
/// (now when not given), as the nine fields of a `struct_time`.
fn broken_down_time(
    i: &mut uast_eval::Interpreter,
    a: uast_eval::Arguments,
) -> crate::library::helpers::Outcome {
    let seconds = match opt(&a, 0, "secs") {
        Some(Value::None) | None => with_environment(i, |e| e.now())?,
        Some(v) => float(i, &v)?,
    };
    let seconds = seconds.floor() as i64;
    let days = seconds.div_euclid(86_400);
    let of_day = seconds.rem_euclid(86_400);
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let before = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][(month - 1) as usize];
    let yday = before + day + i64::from(leap && month > 2);
    // 1970-01-01 was a Thursday; Monday is 0.
    let wday = (days + 3).rem_euclid(7);
    let fields = [
        year,
        month,
        day,
        of_day / 3600,
        of_day / 60 % 60,
        of_day % 60,
        wday,
        yday,
        0,
    ];
    Ok(Value::tuple(
        fields.iter().map(|&n| Value::Int(n.into())).collect(),
    ))
}

/// `_collections`, what `collections` builds on: `namedtuple`, and `OrderedDict`, which is `dict` (whose
/// order is already the order of insertion).
pub(crate) fn collections(builtins: &Map) -> Map {
    module_of(
        "_collections",
        vec![
            (
                "namedtuple",
                native("namedtuple", crate::library::named_tuples::namedtuple),
            ),
            (
                "OrderedDict",
                builtins.get_str("dict").unwrap_or(Value::None),
            ),
        ],
    )
}

pub(crate) fn multiprocessing() -> Map {
    module_of(
        "multiprocessing",
        vec![(
            "cpu_count",
            native("cpu_count", |i, _| {
                Ok(Value::Int(with_environment(i, |e| e.cpu_count())? as i128))
            }),
        )],
    )
}

pub(crate) fn platform() -> Map {
    let system = match std::env::consts::OS {
        "linux" => "Linux",
        "macos" => "Darwin",
        "windows" => "Windows",
        "freebsd" => "FreeBSD",
        other => other,
    };
    let machine = match std::env::consts::ARCH {
        "aarch64" if system == "Darwin" => "arm64",
        other => other,
    };
    module_of(
        "platform",
        vec![
            (
                "system",
                native("system", move |_, _| Ok(Value::str(system))),
            ),
            (
                "machine",
                native("machine", move |_, _| Ok(Value::str(machine))),
            ),
            (
                "processor",
                native("processor", move |_, _| Ok(Value::str(machine))),
            ),
            (
                "python_version",
                native("python_version", |_, _| {
                    let (a, b, c) = crate::library::sys_module::VERSION;
                    Ok(Value::str(format!("{a}.{b}.{c}")))
                }),
            ),
            ("release", native("release", |_, _| Ok(Value::str("")))),
        ],
    )
}

pub(crate) fn errno() -> Map {
    let codes: &[(&str, i128)] = &[
        ("EPERM", 1),
        ("ENOENT", 2),
        ("ESRCH", 3),
        ("EINTR", 4),
        ("EIO", 5),
        ("EBADF", 9),
        ("EAGAIN", 11),
        ("ENOMEM", 12),
        ("EACCES", 13),
        ("EEXIST", 17),
        ("EXDEV", 18),
        ("ENOTDIR", 20),
        ("EISDIR", 21),
        ("EINVAL", 22),
        ("ENOSPC", 28),
        ("EPIPE", 32),
        ("ENOTEMPTY", 39),
    ];
    let mut names = Map::new();
    let mut entries = vec![];
    for &(name, code) in codes {
        entries.push((name, Value::Int(code)));
        names.insert(Value::Int(code), Value::str(name)).ok();
    }
    entries.push(("errorcode", Value::map(names)));
    module_of("errno", entries)
}

/// `importlib`: `import_module`, which imports a dotted name (relative
/// to `package` when it starts with dots) as `import` does, and gives
/// the module itself rather than its top package.
pub(crate) fn importlib() -> Map {
    module_of(
        "importlib",
        vec![(
            "import_module",
            native("import_module", |i, a| {
                let name = arg(i, &a, 0, "name")?;
                let name = text(i, &name)?;
                let dots = name.len() - name.trim_start_matches('.').len();
                let name = if dots == 0 {
                    name.to_string()
                } else {
                    let package = match opt(&a, 1, "package") {
                        Some(Value::None) | None => {
                            return Err(fail(
                                i,
                                ErrorKind::Type,
                                format!(
                                    "the 'package' argument is required to perform a relative import for {name:?}"
                                ),
                            ));
                        }
                        Some(p) => text(i, &p)?,
                    };
                    let mut base: Vec<&str> = package.split('.').collect();
                    if dots > base.len() {
                        return Err(fail(
                            i,
                            ErrorKind::Import,
                            "attempted relative import beyond top-level package",
                        ));
                    }
                    base.truncate(base.len() - (dots - 1));
                    let rest = &name[dots..];
                    if rest.is_empty() {
                        base.join(".")
                    } else {
                        format!("{}.{rest}", base.join("."))
                    }
                };
                import_dotted(i, &name)
            }),
        )],
    )
}

/// Python's types: the types of functions, methods and modules, which a
/// program tests values against with `isinstance`, and `ModuleType` and
/// `SimpleNamespace` to make values of.
pub(crate) fn types() -> Map {
    let kind = |name: &'static str| {
        native(name, move |i, _| {
            Err(fail(
                i,
                ErrorKind::Type,
                format!("cannot create '{name}' instances"),
            ))
        })
    };
    module_of(
        "types",
        vec![
            ("FunctionType", kind("function")),
            ("LambdaType", kind("function")),
            ("MethodType", kind("method")),
            ("BuiltinFunctionType", kind("builtin_function_or_method")),
            ("BuiltinMethodType", kind("builtin_function_or_method")),
            ("GeneratorType", kind("generator")),
            ("CoroutineType", kind("coroutine")),
            ("AsyncGeneratorType", kind("async_generator")),
            ("CodeType", kind("code")),
            ("FrameType", kind("frame")),
            ("TracebackType", kind("traceback")),
            ("NoneType", kind("NoneType")),
            (
                "ModuleType",
                native("module", |i, a| {
                    let name = arg(i, &a, 0, "name")?;
                    let mut module = Map::new();
                    module.insert_str("__name__", name);
                    module.insert_str("__doc__", opt(&a, 1, "doc").unwrap_or(Value::None));
                    Ok(Value::map(module))
                }),
            ),
            (
                "SimpleNamespace",
                native("SimpleNamespace", |_, a| {
                    let mut namespace = Map::new();
                    if let Some(Value::Map(given)) = a.positional.first() {
                        namespace = given.borrow().clone();
                    }
                    for (k, v) in a.keywords {
                        namespace.insert_str(&k, v);
                    }
                    Ok(Value::map(namespace))
                }),
            ),
        ],
    )
}
