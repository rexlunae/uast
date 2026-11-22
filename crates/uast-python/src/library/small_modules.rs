//! Small native modules: `time`, `platform`, `errno`,
//! `importlib`.

use crate::library::builtins::import_dotted;
use crate::library::helpers::{arg, fail, float, native, only, opt, text};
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
            ("strftime", native("strftime", strftime)),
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

/// `time.strftime(format, t)`: the broken-down time `t` (now when not
/// given) written as `format` says, in the C locale.
fn strftime(
    i: &mut uast_eval::Interpreter,
    a: uast_eval::Arguments,
) -> crate::library::helpers::Outcome {
    let format = match arg(i, &a, 0, "format")? {
        Value::Str(s) => s,
        other => {
            return Err(fail(
                i,
                uast_eval::ErrorKind::Type,
                format!(
                    "strftime() argument 1 must be str, not {}",
                    other.kind_name()
                ),
            ));
        }
    };
    let t = match opt(&a, 1, "t") {
        Some(t) => t,
        None => broken_down_time(i, uast_eval::Arguments::new(vec![]))?,
    };
    let fields = i.elements(&t)?;
    if fields.len() != 9 {
        return Err(fail(
            i,
            uast_eval::ErrorKind::Type,
            format!(
                "strftime(): a time is a sequence of 9 fields, not {}",
                fields.len()
            ),
        ));
    }
    let mut f = [0i128; 9];
    for (at, v) in fields.iter().take(9).enumerate() {
        f[at] = crate::library::helpers::integer(i, v)?;
    }
    let [year, month, day, hour, minute, second, wday, yday, _] = f;
    const DAYS: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let day_name = DAYS[wday.rem_euclid(7) as usize];
    let month_name = MONTHS[(month - 1).rem_euclid(12) as usize];
    let hour12 = if hour % 12 == 0 { 12 } else { hour % 12 };
    let mut out = String::new();
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('Y') => out.push_str(&year.to_string()),
            Some('y') => out.push_str(&format!("{:02}", year.rem_euclid(100))),
            Some('m') => out.push_str(&format!("{month:02}")),
            Some('d') => out.push_str(&format!("{day:02}")),
            Some('e') => out.push_str(&format!("{day:2}")),
            Some('H') => out.push_str(&format!("{hour:02}")),
            Some('I') => out.push_str(&format!("{hour12:02}")),
            Some('M') => out.push_str(&format!("{minute:02}")),
            Some('S') => out.push_str(&format!("{second:02}")),
            Some('j') => out.push_str(&format!("{yday:03}")),
            Some('p') => out.push_str(if hour < 12 { "AM" } else { "PM" }),
            Some('a') => out.push_str(&day_name[..3]),
            Some('A') => out.push_str(day_name),
            Some('b') | Some('h') => out.push_str(&month_name[..3]),
            Some('B') => out.push_str(month_name),
            Some('w') => out.push_str(&((wday + 1) % 7).to_string()),
            Some('u') => out.push_str(&(wday + 1).to_string()),
            Some('Z') => out.push_str("UTC"),
            Some('z') => out.push_str("+0000"),
            Some('F') => out.push_str(&format!("{year}-{month:02}-{day:02}")),
            Some('T') => out.push_str(&format!("{hour:02}:{minute:02}:{second:02}")),
            Some('D') => out.push_str(&format!("{month:02}/{day:02}/{:02}", year.rem_euclid(100))),
            Some('R') => out.push_str(&format!("{hour:02}:{minute:02}")),
            Some('c') => out.push_str(&format!(
                "{} {} {day:2} {hour:02}:{minute:02}:{second:02} {year}",
                &day_name[..3],
                &month_name[..3]
            )),
            Some('x') => out.push_str(&format!("{month:02}/{day:02}/{:02}", year.rem_euclid(100))),
            Some('X') => out.push_str(&format!("{hour:02}:{minute:02}:{second:02}")),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('%') => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    Ok(Value::str(out))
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

/// `_operator`, what `operator` takes natively: `index`, which finds
/// `__index__` as Python finds a special method, on the class and bound
/// as the class has it (a static or class method takes no object).
pub(crate) fn operator() -> Map {
    module_of(
        "_operator",
        vec![(
            "index",
            native("index", |i, a| {
                let value = only(i, &a, "_operator.index")?;
                crate::library::sys_module::index(i, &value).map(Value::Int)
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
            (
                "python_version_tuple",
                native("python_version_tuple", |_, _| {
                    let (a, b, c) = crate::library::sys_module::VERSION;
                    Ok(Value::tuple(vec![
                        Value::str(a.to_string()),
                        Value::str(b.to_string()),
                        Value::str(c.to_string()),
                    ]))
                }),
            ),
            ("release", native("release", |_, _| Ok(Value::str("")))),
        ],
    )
}

/// Linux's error numbers by name, as CPython's `errno` has them. Each
/// number's `errorcode` name is its first; [`errno`] adds other names.
pub(crate) const ERROR_NUMBERS: &[(&str, i128)] = &[
    ("EPERM", 1),
    ("ENOENT", 2),
    ("ESRCH", 3),
    ("EINTR", 4),
    ("EIO", 5),
    ("ENXIO", 6),
    ("E2BIG", 7),
    ("ENOEXEC", 8),
    ("EBADF", 9),
    ("ECHILD", 10),
    ("EAGAIN", 11),
    ("ENOMEM", 12),
    ("EACCES", 13),
    ("EFAULT", 14),
    ("ENOTBLK", 15),
    ("EBUSY", 16),
    ("EEXIST", 17),
    ("EXDEV", 18),
    ("ENODEV", 19),
    ("ENOTDIR", 20),
    ("EISDIR", 21),
    ("EINVAL", 22),
    ("ENFILE", 23),
    ("EMFILE", 24),
    ("ENOTTY", 25),
    ("ETXTBSY", 26),
    ("EFBIG", 27),
    ("ENOSPC", 28),
    ("ESPIPE", 29),
    ("EROFS", 30),
    ("EMLINK", 31),
    ("EPIPE", 32),
    ("EDOM", 33),
    ("ERANGE", 34),
    ("EDEADLOCK", 35),
    ("ENAMETOOLONG", 36),
    ("ENOLCK", 37),
    ("ENOSYS", 38),
    ("ENOTEMPTY", 39),
    ("ELOOP", 40),
    ("ENOMSG", 42),
    ("EIDRM", 43),
    ("ECHRNG", 44),
    ("EL2NSYNC", 45),
    ("EL3HLT", 46),
    ("EL3RST", 47),
    ("ELNRNG", 48),
    ("EUNATCH", 49),
    ("ENOCSI", 50),
    ("EL2HLT", 51),
    ("EBADE", 52),
    ("EBADR", 53),
    ("EXFULL", 54),
    ("ENOANO", 55),
    ("EBADRQC", 56),
    ("EBADSLT", 57),
    ("EBFONT", 59),
    ("ENOSTR", 60),
    ("ENODATA", 61),
    ("ETIME", 62),
    ("ENOSR", 63),
    ("ENONET", 64),
    ("ENOPKG", 65),
    ("EREMOTE", 66),
    ("ENOLINK", 67),
    ("EADV", 68),
    ("ESRMNT", 69),
    ("ECOMM", 70),
    ("EPROTO", 71),
    ("EMULTIHOP", 72),
    ("EDOTDOT", 73),
    ("EBADMSG", 74),
    ("EOVERFLOW", 75),
    ("ENOTUNIQ", 76),
    ("EBADFD", 77),
    ("EREMCHG", 78),
    ("ELIBACC", 79),
    ("ELIBBAD", 80),
    ("ELIBSCN", 81),
    ("ELIBMAX", 82),
    ("ELIBEXEC", 83),
    ("EILSEQ", 84),
    ("ERESTART", 85),
    ("ESTRPIPE", 86),
    ("EUSERS", 87),
    ("ENOTSOCK", 88),
    ("EDESTADDRREQ", 89),
    ("EMSGSIZE", 90),
    ("EPROTOTYPE", 91),
    ("ENOPROTOOPT", 92),
    ("EPROTONOSUPPORT", 93),
    ("ESOCKTNOSUPPORT", 94),
    ("ENOTSUP", 95),
    ("EPFNOSUPPORT", 96),
    ("EAFNOSUPPORT", 97),
    ("EADDRINUSE", 98),
    ("EADDRNOTAVAIL", 99),
    ("ENETDOWN", 100),
    ("ENETUNREACH", 101),
    ("ENETRESET", 102),
    ("ECONNABORTED", 103),
    ("ECONNRESET", 104),
    ("ENOBUFS", 105),
    ("EISCONN", 106),
    ("ENOTCONN", 107),
    ("ESHUTDOWN", 108),
    ("ETOOMANYREFS", 109),
    ("ETIMEDOUT", 110),
    ("ECONNREFUSED", 111),
    ("EHOSTDOWN", 112),
    ("EHOSTUNREACH", 113),
    ("EALREADY", 114),
    ("EINPROGRESS", 115),
    ("ESTALE", 116),
    ("EUCLEAN", 117),
    ("ENOTNAM", 118),
    ("ENAVAIL", 119),
    ("EISNAM", 120),
    ("EREMOTEIO", 121),
    ("EDQUOT", 122),
    ("ENOMEDIUM", 123),
    ("EMEDIUMTYPE", 124),
    ("ECANCELED", 125),
    ("ENOKEY", 126),
    ("EKEYEXPIRED", 127),
    ("EKEYREVOKED", 128),
    ("EKEYREJECTED", 129),
    ("EOWNERDEAD", 130),
    ("ENOTRECOVERABLE", 131),
    ("ERFKILL", 132),
];

/// `errno`: [`ERROR_NUMBERS`], the other names some of them have, and
/// `errorcode`, each number's first name.
pub(crate) fn errno() -> Map {
    let aliases: &[(&str, i128)] = &[("EDEADLK", 35), ("EOPNOTSUPP", 95), ("EWOULDBLOCK", 11)];
    let mut names = Map::new();
    let mut entries = vec![];
    for &(name, code) in ERROR_NUMBERS {
        entries.push((name, Value::Int(code)));
        names.insert(Value::Int(code), Value::str(name)).ok();
    }
    for &(name, code) in aliases {
        entries.push((name, Value::Int(code)));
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

/// The types of the values that have no class of their own here (a
/// function, a generator, `None`), each under the name the `types` module
/// has for it. A program tests values against them with `isinstance`;
/// none of them makes a value when called. Two names of one type are one
/// value.
pub(crate) fn kinds() -> Vec<(&'static str, Value)> {
    let kind = |name: &'static str| {
        let kind = native(name, move |i, _| {
            Err(fail(
                i,
                ErrorKind::Type,
                format!("cannot create '{name}' instances"),
            ))
        });
        if let Value::Native(made) = &kind {
            made.fields
                .borrow_mut()
                .insert_str(crate::library::builtins::KIND, Value::Bool(true));
        }
        kind
    };
    let function = kind("function");
    let builtin = kind("builtin_function_or_method");
    vec![
        ("FunctionType", function.clone()),
        ("LambdaType", function),
        ("MethodType", kind("method")),
        ("BuiltinFunctionType", builtin.clone()),
        ("BuiltinMethodType", builtin),
        ("GeneratorType", kind("generator")),
        ("CoroutineType", kind("coroutine")),
        ("AsyncGeneratorType", kind("async_generator")),
        ("CodeType", kind("code")),
        ("FrameType", kind("frame")),
        ("TracebackType", kind("traceback")),
        ("NoneType", kind("NoneType")),
        ("EllipsisType", kind("ellipsis")),
        ("MemberDescriptorType", kind("member_descriptor")),
        ("GetSetDescriptorType", kind("getset_descriptor")),
        ("WrapperDescriptorType", kind("wrapper_descriptor")),
        ("MethodWrapperType", kind("method-wrapper")),
        ("MethodDescriptorType", kind("method_descriptor")),
        ("ClassMethodDescriptorType", kind("classmethod_descriptor")),
        ("NotImplementedType", kind("NotImplementedType")),
    ]
}

/// Python's types: `kinds`, the types of functions, methods and the like,
/// and `ModuleType` and `SimpleNamespace` to make values of.
pub(crate) fn types(kinds: Vec<(&'static str, Value)>) -> Map {
    let mut types = module_of("types", kinds);
    let rest: Vec<(&str, Value)> = vec![
        // `list[int]` means what `list` does here: subscripting a class
        // gives the class.
        (
            "GenericAlias",
            native("GenericAlias", |i, a| arg(i, &a, 0, "origin")),
        ),
        // A read-only view of a mapping: the mapping itself.
        (
            "MappingProxyType",
            native("MappingProxyType", |i, a| arg(i, &a, 0, "mapping")),
        ),
        // The bases a class statement would use for `bases`: one that
        // is no class and has `__mro_entries__` gives its own in its
        // place. With none of those, `bases` itself.
        (
            "resolve_bases",
            native("resolve_bases", |i, a| {
                let bases = arg(i, &a, 0, "bases")?;
                let given = i.elements(&bases)?;
                let mut resolved = vec![];
                let mut changed = false;
                for base in &given {
                    let entries = match base {
                        Value::Class(_) | Value::Native(_) => None,
                        // Only a missing one is none: any other
                        // failure of the lookup is the caller's.
                        _ => match i.member(base, "__mro_entries__") {
                            Ok(entries) => Some(entries),
                            Err(e) if crate::library::builtins::is_attribute_error(i, &e) => None,
                            Err(e) => return Err(e),
                        },
                    };
                    match entries {
                        Some(entries) => {
                            let given = uast_eval::Arguments::new(vec![bases.clone()]);
                            let own = i.call(&entries, given)?;
                            if !matches!(own, Value::Tuple(_)) {
                                return Err(fail(
                                    i,
                                    ErrorKind::Type,
                                    "__mro_entries__ must return a tuple",
                                ));
                            }
                            resolved.extend(i.elements(&own)?);
                            changed = true;
                        }
                        None => resolved.push(base.clone()),
                    }
                }
                Ok(if changed {
                    Value::tuple(resolved)
                } else {
                    bases
                })
            }),
        ),
        (
            "ModuleType",
            native("module", |i, a| {
                let name = arg(i, &a, 0, "name")?;
                let mut module = Map::namespace();
                module.insert_str("__name__", name);
                module.insert_str("__doc__", opt(&a, 1, "doc").unwrap_or(Value::None));
                Ok(Value::map(module))
            }),
        ),
        (
            "SimpleNamespace",
            native("SimpleNamespace", |_, a| {
                // A namespace's keys are its attributes, so the
                // dictionary given is copied into a fresh map rather
                // than cloned, which would keep its keys data only.
                let mut namespace = Map::new();
                if let Some(Value::Map(given)) = a.positional.first() {
                    namespace.extend_keyed(&given.borrow());
                }
                for (k, v) in a.keywords {
                    namespace.insert_str(&k, v);
                }
                Ok(Value::map(namespace))
            }),
        ),
    ];
    for (name, value) in rest {
        types.insert_str(name, value);
    }
    types
}

/// `_gc`: the interpreter's cycle collector, under lib/gc.py.
pub(crate) fn gc() -> Map {
    module_of(
        "_gc",
        vec![
            (
                "collect",
                native("collect", |i, _| Ok(Value::Int(i.collect() as i128))),
            ),
            (
                "enable",
                native("enable", |i, _| {
                    i.set_collecting(true);
                    Ok(Value::None)
                }),
            ),
            (
                "disable",
                native("disable", |i, _| {
                    i.set_collecting(false);
                    Ok(Value::None)
                }),
            ),
            (
                "isenabled",
                native("isenabled", |i, _| Ok(Value::Bool(i.collecting()))),
            ),
            (
                "stats",
                native("stats", |i, _| {
                    let stats = i.collections().map(|(runs, freed)| {
                        Value::tuple(vec![Value::Int(runs as i128), Value::Int(freed as i128)])
                    });
                    Ok(Value::tuple(stats.to_vec()))
                }),
            ),
            (
                "threshold",
                native("threshold", |i, _| {
                    Ok(Value::Int(i.collect_threshold().0 as i128))
                }),
            ),
            (
                "count",
                native("count", |i, _| {
                    Ok(Value::Int(i.collect_threshold().1 as i128))
                }),
            ),
            (
                "set_threshold",
                native("set_threshold", |i, a| {
                    // A C int, as CPython reads it.
                    let threshold = match arg(i, &a, 0, "threshold")? {
                        Value::Int(n) => i32::try_from(n).map_err(|_| {
                            let message = if i64::try_from(n).is_err() {
                                "Python int too large to convert to C long"
                            } else if n < 0 {
                                "signed integer is less than minimum"
                            } else {
                                "signed integer is greater than maximum"
                            };
                            fail(i, ErrorKind::Overflow, message)
                        })?,
                        Value::Bool(b) => i32::from(b),
                        _ => {
                            return Err(fail(i, ErrorKind::Type, "the threshold is an integer"));
                        }
                    };
                    i.set_collect_threshold(threshold);
                    Ok(Value::None)
                }),
            ),
        ],
    )
}
