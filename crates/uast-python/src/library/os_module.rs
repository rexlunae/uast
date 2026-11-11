//! The `os` module.

use crate::library::helpers::{Outcome, arg, native, opt, text};
use crate::library::modules::{module_of, os_error, with_environment};
use crate::library::path_module::{self, join};
use crate::library::python_host::PythonHost;
use uast_eval::{Arguments, Interpreter, Map, Value};

pub(crate) fn module(host: &mut PythonHost) -> Map {
    let mut environ = Map::new();
    for (k, v) in host.environment.variables() {
        environ.insert_str(&k, Value::str(v));
    }
    let path = Value::map(path_module::module());
    module_of(
        "os",
        vec![
            ("environ", Value::map(environ)),
            ("path", path),
            ("name", Value::str("posix")),
            ("sep", Value::str("/")),
            ("pathsep", Value::str(":")),
            ("linesep", Value::str("\n")),
            ("curdir", Value::str(".")),
            ("pardir", Value::str("..")),
            ("devnull", Value::str("/dev/null")),
            (
                "getcwd",
                native("getcwd", |i, _| {
                    Ok(Value::str(with_environment(i, |e| e.current_dir())?))
                }),
            ),
            (
                "chdir",
                native("chdir", |i, a| {
                    let path = arg(i, &a, 0, "path")?;
                    let path = text(i, &path)?;
                    match with_environment(i, |e| e.set_current_dir(&path))? {
                        Ok(()) => Ok(Value::None),
                        Err(e) => Err(os_error(i, &e, &path)),
                    }
                }),
            ),
            (
                "listdir",
                native("listdir", |i, a| {
                    let path = match opt(&a, 0, "path") {
                        Some(p) => text(i, &p)?.to_string(),
                        None => ".".into(),
                    };
                    match with_environment(i, |e| e.list_dir(&path))? {
                        Ok(names) => Ok(Value::list(names.into_iter().map(Value::str).collect())),
                        Err(e) => Err(os_error(i, &e, &path)),
                    }
                }),
            ),
            ("mkdir", native("mkdir", |i, a| make_dirs(i, a, false))),
            ("makedirs", native("makedirs", |i, a| make_dirs(i, a, true))),
            ("remove", native("remove", remove)),
            ("unlink", native("unlink", remove)),
            ("rmdir", native("rmdir", remove)),
            ("rename", native("rename", rename)),
            ("replace", native("replace", rename)),
            (
                "getenv",
                native("getenv", |i, a| {
                    let name = arg(i, &a, 0, "key")?;
                    let name = text(i, &name)?;
                    let found = variable(i, &name)?;
                    Ok(match found {
                        Some(v) => Value::str(v),
                        None => a.get(1, "default").cloned().unwrap_or(Value::None),
                    })
                }),
            ),
            (
                "cpu_count",
                native("cpu_count", |i, _| {
                    Ok(Value::Int(with_environment(i, |e| e.cpu_count())? as i128))
                }),
            ),
            ("getpid", native("getpid", |_, _| Ok(Value::Int(1)))),
            ("stat", native("stat", stat)),
            ("walk", native("walk", walk)),
            ("fspath", native("fspath", |i, a| arg(i, &a, 0, "path"))),
        ],
    )
}

fn variable(i: &mut Interpreter, name: &str) -> Result<Option<String>, uast_eval::Exception> {
    with_environment(i, |e| {
        e.variables()
            .into_iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    })
}

fn make_dirs(i: &mut Interpreter, a: Arguments, parents: bool) -> Outcome {
    let path = arg(i, &a, 0, "name")?;
    let path = text(i, &path)?.to_string();
    let exist_ok = a.keyword("exist_ok").is_some_and(Value::truthy);
    let mut todo = vec![];
    if parents {
        let mut at = path.trim_end_matches('/').to_string();
        while !at.is_empty() && !with_environment(i, |e| e.exists(&at))? {
            todo.push(at.clone());
            at = path_module::split(&at).0;
        }
        todo.reverse();
        if todo.is_empty() && !exist_ok {
            let error = std::io::Error::from(std::io::ErrorKind::AlreadyExists);
            return Err(os_error(i, &error, &path));
        }
    } else {
        todo.push(path.clone());
    }
    for dir in todo {
        if let Err(e) = with_environment(i, |e| e.make_dir(&dir))? {
            return Err(os_error(i, &e, &dir));
        }
    }
    Ok(Value::None)
}

fn remove(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = text(i, &path)?;
    match with_environment(i, |e| e.remove(&path))? {
        Ok(()) => Ok(Value::None),
        Err(e) => Err(os_error(i, &e, &path)),
    }
}

fn rename(i: &mut Interpreter, a: Arguments) -> Outcome {
    let from = arg(i, &a, 0, "src")?;
    let from = text(i, &from)?;
    let to = arg(i, &a, 1, "dst")?;
    let to = text(i, &to)?;
    match with_environment(i, |e| e.rename(&from, &to))? {
        Ok(()) => Ok(Value::None),
        Err(e) => Err(os_error(i, &e, &from)),
    }
}

/// What `stat` gives that the environment knows: the modification time
/// and the kind of file.
fn stat(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = text(i, &path)?;
    let (modified, directory) = with_environment(i, |e| (e.modified(&path), e.is_dir(&path)))?;
    let modified = modified.map_err(|e| os_error(i, &e, &path))?;
    let size = if directory {
        0
    } else {
        with_environment(i, |e| e.read(&path).map(|b| b.len()).unwrap_or(0))?
    };
    let mut m = Map::new();
    m.insert_str("st_mtime", Value::Float(modified));
    m.insert_str("st_size", Value::Int(size as i128));
    m.insert_str(
        "st_mode",
        Value::Int(if directory { 0o040755 } else { 0o100644 }),
    );
    Ok(Value::map(m))
}

/// `os.walk(top)`, top down.
fn walk(i: &mut Interpreter, a: Arguments) -> Outcome {
    let top = arg(i, &a, 0, "top")?;
    let top = text(i, &top)?.to_string();
    let mut out = vec![];
    let mut pending = vec![top];
    while let Some(dir) = pending.pop() {
        let Ok(names) = with_environment(i, |e| e.list_dir(&dir))? else {
            continue;
        };
        let mut dirs = vec![];
        let mut files = vec![];
        for name in names {
            let full = join(&[dir.clone(), name.clone()]);
            if with_environment(i, |e| e.is_dir(&full))? {
                dirs.push(name);
            } else {
                files.push(name);
            }
        }
        for d in dirs.iter().rev() {
            pending.push(join(&[dir.clone(), d.clone()]));
        }
        out.push(Value::tuple(vec![
            Value::str(&dir),
            Value::list(dirs.into_iter().map(Value::str).collect()),
            Value::list(files.into_iter().map(Value::str).collect()),
        ]));
    }
    Ok(Value::list(out))
}
