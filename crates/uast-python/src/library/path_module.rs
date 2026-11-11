//! The `os.path` module, for POSIX paths.

use crate::library::helpers::{Outcome, arg, native, opt, text};
use crate::library::modules::{module_of, os_error, with_environment};
use uast_eval::{Arguments, Exception, Interpreter, Map, Value};

/// A path function on strings alone.
type Pure = fn(&[String]) -> Value;

pub(crate) fn module() -> Map {
    let pure: &[(&str, Pure)] = &[
        ("join", |p| Value::str(join(p))),
        ("normpath", |p| Value::str(normpath(&p[0]))),
        ("dirname", |p| Value::str(split(&p[0]).0)),
        ("basename", |p| Value::str(split(&p[0]).1)),
        ("split", |p| {
            let (head, tail) = split(&p[0]);
            Value::tuple(vec![Value::str(head), Value::str(tail)])
        }),
        ("splitext", |p| {
            let (root, ext) = splitext(&p[0]);
            Value::tuple(vec![Value::str(root), Value::str(ext)])
        }),
        ("isabs", |p| Value::Bool(p[0].starts_with('/'))),
        ("normcase", |p| Value::str(&p[0])),
        // POSIX paths have no drive.
        ("splitdrive", |p| {
            Value::tuple(vec![Value::str(""), Value::str(&p[0])])
        }),
    ];
    let mut entries: Vec<(&str, Value)> = vec![
        ("sep", Value::str("/")),
        ("pathsep", Value::str(":")),
        ("curdir", Value::str(".")),
        ("pardir", Value::str("..")),
        ("extsep", Value::str(".")),
        ("altsep", Value::None),
        ("devnull", Value::str("/dev/null")),
    ];
    for &(name, f) in pure {
        entries.push((
            name,
            native(name, move |i, a| {
                let parts = strings(i, &a)?;
                Ok(f(&parts))
            }),
        ));
    }
    entries.push(("exists", native("exists", |i, a| test(i, a, Test::Exists))));
    entries.push((
        "lexists",
        native("lexists", |i, a| test(i, a, Test::Exists)),
    ));
    entries.push(("isdir", native("isdir", |i, a| test(i, a, Test::Directory))));
    entries.push(("isfile", native("isfile", |i, a| test(i, a, Test::File))));
    entries.push(("islink", native("islink", |_, _| Ok(Value::Bool(false)))));
    entries.push(("abspath", native("abspath", abspath)));
    entries.push(("realpath", native("realpath", abspath)));
    entries.push(("relpath", native("relpath", relpath)));
    entries.push(("expanduser", native("expanduser", expanduser)));
    entries.push(("getmtime", native("getmtime", getmtime)));
    module_of("posixpath", entries)
}

fn strings(i: &mut Interpreter, a: &Arguments) -> Result<Vec<String>, Exception> {
    let mut out = vec![];
    for v in &a.positional {
        out.push(text(i, v)?.to_string());
    }
    if out.is_empty() {
        let path = arg(i, a, 0, "path")?;
        out.push(text(i, &path)?.to_string());
    }
    Ok(out)
}

pub(crate) fn join(parts: &[String]) -> String {
    let mut out = String::new();
    for p in parts {
        if p.starts_with('/') {
            out = p.clone();
        } else if out.is_empty() || out.ends_with('/') {
            out.push_str(p);
        } else {
            out.push('/');
            out.push_str(p);
        }
    }
    out
}

pub(crate) fn normpath(path: &str) -> String {
    if path.is_empty() {
        return ".".into();
    }
    // POSIX keeps exactly two leading slashes.
    let leading = if path.starts_with("//") && !path.starts_with("///") {
        "//"
    } else if path.starts_with('/') {
        "/"
    } else {
        ""
    };
    let mut parts: Vec<&str> = vec![];
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if leading.is_empty() {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let joined = format!("{leading}{}", parts.join("/"));
    if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

pub(crate) fn split(path: &str) -> (String, String) {
    let at = path.rfind('/').map_or(0, |n| n + 1);
    let (head, tail) = path.split_at(at);
    let trimmed = head.trim_end_matches('/');
    let head = if trimmed.is_empty() { head } else { trimmed };
    (head.to_string(), tail.to_string())
}

pub(crate) fn splitext(path: &str) -> (String, String) {
    let base_start = path.rfind('/').map_or(0, |n| n + 1);
    let base = &path[base_start..];
    let dots = base.len() - base.trim_start_matches('.').len();
    match base[dots..].rfind('.') {
        Some(at) => {
            let at = base_start + dots + at;
            (path[..at].to_string(), path[at..].to_string())
        }
        None => (path.to_string(), String::new()),
    }
}

enum Test {
    Exists,
    Directory,
    File,
}

fn test(i: &mut Interpreter, a: Arguments, test: Test) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let Value::Str(path) = path else {
        return Ok(Value::Bool(false));
    };
    with_environment(i, |e| {
        Value::Bool(match test {
            Test::Exists => e.exists(&path),
            Test::Directory => e.is_dir(&path),
            Test::File => e.exists(&path) && !e.is_dir(&path),
        })
    })
}

pub(crate) fn absolute(i: &mut Interpreter, path: &str) -> Result<String, Exception> {
    if path.starts_with('/') {
        return Ok(normpath(path));
    }
    let cwd = with_environment(i, |e| e.current_dir())?;
    Ok(normpath(&join(&[cwd, path.to_string()])))
}

fn abspath(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = text(i, &path)?;
    Ok(Value::str(absolute(i, &path)?))
}

fn relpath(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = text(i, &path)?;
    let start = match opt(&a, 1, "start") {
        Some(s) => text(i, &s)?.to_string(),
        None => ".".into(),
    };
    let path = absolute(i, &path)?;
    let start = absolute(i, &start)?;
    let p: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let s: Vec<&str> = start.split('/').filter(|s| !s.is_empty()).collect();
    let common = p.iter().zip(&s).take_while(|(a, b)| a == b).count();
    let mut out: Vec<&str> = vec![".."; s.len() - common];
    out.extend(&p[common..]);
    Ok(Value::str(if out.is_empty() {
        ".".to_string()
    } else {
        out.join("/")
    }))
}

fn expanduser(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = text(i, &path)?;
    if !(path.as_ref() == "~" || path.starts_with("~/")) {
        return Ok(Value::str(&*path));
    }
    let home = with_environment(i, |e| {
        e.variables()
            .into_iter()
            .find(|(k, _)| k == "HOME")
            .map(|(_, v)| v)
    })?;
    Ok(Value::str(match home {
        Some(home) => format!("{}{}", home.trim_end_matches('/'), &path[1..]),
        None => path.to_string(),
    }))
}

fn getmtime(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = text(i, &path)?;
    match with_environment(i, |e| e.modified(&path))? {
        Ok(t) => Ok(Value::Float(t)),
        Err(e) => Err(os_error(i, &e, &path)),
    }
}
