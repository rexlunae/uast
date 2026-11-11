//! Small native modules: `time`, `multiprocessing`, `platform`, `errno`.

use crate::library::helpers::{arg, float, native};
use crate::library::modules::{module_of, with_environment};
use uast_eval::{Map, Value};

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

/// `collections`: `namedtuple`, and `OrderedDict`, which is `dict` (whose
/// order is already the order of insertion).
pub(crate) fn collections(builtins: &Map) -> Map {
    module_of(
        "collections",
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
