//! The `os` module.

use crate::library::environment::FileStatus;
use crate::library::helpers::{Outcome, arg, native, opt, path_text, text};
use crate::library::modules::{module_of, os_error, with_environment};
use crate::library::named_tuples::{self, Shape};
use crate::library::path_module::{self, join};
use crate::library::python_host::PythonHost;
use uast_eval::{Arguments, Exception, Interpreter, Map, Value};

pub(crate) fn module(host: &mut PythonHost) -> Map {
    let mut environ = Map::new();
    for (k, v) in host.environment.variables() {
        environ.insert_str(&k, Value::str(v));
    }
    let environ = Value::map(environ);
    host.environ = Some(environ.clone());
    let path = Value::map(path_module::module());
    // The class of objects that stand for a path through `__fspath__`.
    let path_like = crate::library::builtins::plain_class_of(host, "PathLike");
    module_of(
        "os",
        vec![
            ("PathLike", path_like),
            ("environ", environ),
            ("path", path),
            ("name", Value::str("posix")),
            ("sep", Value::str("/")),
            ("pathsep", Value::str(":")),
            ("linesep", Value::str("\n")),
            ("curdir", Value::str(".")),
            ("pardir", Value::str("..")),
            ("devnull", Value::str("/dev/null")),
            ("altsep", Value::None),
            ("extsep", Value::str(".")),
            ("O_RDONLY", Value::Int(0)),
            ("O_WRONLY", Value::Int(1)),
            ("O_RDWR", Value::Int(2)),
            ("O_CREAT", Value::Int(0o100)),
            ("O_EXCL", Value::Int(0o200)),
            ("O_TRUNC", Value::Int(0o1000)),
            ("O_APPEND", Value::Int(0o2000)),
            ("O_NONBLOCK", Value::Int(0o4000)),
            ("O_DIRECTORY", Value::Int(0o200000)),
            ("O_NOFOLLOW", Value::Int(0o400000)),
            ("O_CLOEXEC", Value::Int(0o2000000)),
            ("F_OK", Value::Int(0)),
            ("X_OK", Value::Int(1)),
            ("W_OK", Value::Int(2)),
            ("R_OK", Value::Int(4)),
            ("SEEK_SET", Value::Int(0)),
            ("SEEK_CUR", Value::Int(1)),
            ("SEEK_END", Value::Int(2)),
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
                    let path = path_text(i, &path)?;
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
                        Some(p) => path_text(i, &p)?.to_string(),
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
            ("rmdir", native("rmdir", remove_dir)),
            ("rename", native("rename", rename)),
            ("symlink", native("symlink", symlink)),
            ("readlink", native("readlink", readlink)),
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
            (
                "stat",
                native("stat", |i, a| {
                    let follow = !matches!(
                        a.keywords
                            .iter()
                            .find(|(k, _)| &**k == "follow_symlinks")
                            .map(|(_, v)| v),
                        Some(Value::Bool(false))
                    );
                    stat(i, a, follow)
                }),
            ),
            // A symbolic link itself, not the file it names.
            ("lstat", native("lstat", |i, a| stat(i, a, false))),
            (
                "scandir",
                native("scandir", |i, a| {
                    let module = i.import("_os_scandir")?;
                    let scandir = i.member(&module, "scandir")?;
                    i.call(&scandir, a)
                }),
            ),
            ("walk", native("walk", walk)),
            // Leaving at once: the run ends with the status, as SystemExit
            // ends it.
            ("_exit", native("_exit", crate::library::builtins::exit)),
            (
                "fspath",
                native("fspath", |i, a| {
                    let path = arg(i, &a, 0, "path")?;
                    match path {
                        Value::Str(_) | Value::Bytes(_) => Ok(path),
                        _ => Ok(Value::Str(path_text(i, &path)?)),
                    }
                }),
            ),
            // A path as text, from bytes in the file system's encoding.
            (
                "fsdecode",
                native("fsdecode", |i, a| match arg(i, &a, 0, "filename")? {
                    Value::Bytes(b) => Ok(Value::str(String::from_utf8_lossy(&b))),
                    other => Ok(other),
                }),
            ),
            (
                "fsencode",
                native("fsencode", |i, a| match arg(i, &a, 0, "filename")? {
                    Value::Str(s) => Ok(Value::bytes(s.as_bytes())),
                    other => Ok(other),
                }),
            ),
        ],
    )
}

/// The variable `name`, as `os.environ` has it now.
pub(crate) fn variable(i: &mut Interpreter, name: &str) -> Result<Option<String>, Exception> {
    Ok(variables(i)?
        .into_iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v))
}

/// The environment variables as the program has left them: `os.environ`
/// once `os` is imported, so that what it sets reaches the programs it
/// runs; the environment's own before.
pub(crate) fn variables(i: &mut Interpreter) -> Result<Vec<(String, String)>, Exception> {
    let environ = i.host_as::<PythonHost>().and_then(|h| h.environ.clone());
    let Some(environ) = environ else {
        return with_environment(i, |e| e.variables());
    };
    let entries: Vec<(Value, Value)> = match &environ {
        Value::Map(m) => m
            .borrow()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        _ => vec![],
    };
    let mut out = vec![];
    for (k, v) in entries {
        out.push((text(i, &k)?.to_string(), text(i, &v)?.to_string()));
    }
    Ok(out)
}

fn make_dirs(i: &mut Interpreter, a: Arguments, parents: bool) -> Outcome {
    let path = arg(i, &a, 0, "name")?;
    let path = path_text(i, &path)?.to_string();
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
    let path = path_text(i, &path)?;
    match with_environment(i, |e| e.remove(&path))? {
        Ok(()) => Ok(Value::None),
        Err(e) => Err(os_error(i, &e, &path)),
    }
}

fn remove_dir(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?;
    match with_environment(i, |e| e.remove_dir(&path))? {
        Ok(()) => Ok(Value::None),
        Err(e) => Err(os_error(i, &e, &path)),
    }
}

fn rename(i: &mut Interpreter, a: Arguments) -> Outcome {
    let from = arg(i, &a, 0, "src")?;
    let from = path_text(i, &from)?;
    let to = arg(i, &a, 1, "dst")?;
    let to = path_text(i, &to)?;
    match with_environment(i, |e| e.rename(&from, &to))? {
        Ok(()) => Ok(Value::None),
        Err(e) => Err(os_error(i, &e, &from)),
    }
}

/// `os.symlink(src, dst)`: makes `dst` a symbolic link to `src`.
fn symlink(i: &mut Interpreter, a: Arguments) -> Outcome {
    let target = arg(i, &a, 0, "src")?;
    let target = path_text(i, &target)?;
    let path = arg(i, &a, 1, "dst")?;
    let path = path_text(i, &path)?;
    match with_environment(i, |e| e.symlink(&target, &path))? {
        Ok(()) => Ok(Value::None),
        Err(e) => Err(os_error(i, &e, &path)),
    }
}

/// `os.readlink(path)`: where the symbolic link `path` points.
fn readlink(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?;
    match with_environment(i, |e| e.read_link(&path))? {
        Ok(target) => Ok(Value::str(target)),
        Err(e) => Err(os_error(i, &e, &path)),
    }
}

/// What `stat` gives that the environment knows: the modification time
/// and the kind of file. A symbolic link is followed to the file it names unless `follow` is
/// false, when it is described itself.
fn stat(i: &mut Interpreter, a: Arguments, follow: bool) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?;
    let link = !follow && with_environment(i, |e| e.is_link(&path))?;
    let (status, mode) = if link {
        // The link's own: its kind, and the length of what it holds as its
        // size; the times and identity of what it names, where that is.
        let target =
            with_environment(i, |e| e.read_link(&path))?.map_err(|e| os_error(i, &e, &path))?;
        let mut status = with_environment(i, |e| e.status(&path))?.unwrap_or(FileStatus {
            size: 0,
            accessed: 0.0,
            modified: 0.0,
            changed: 0.0,
            identity: None,
        });
        status.size = target.len() as u64;
        (status, 0o120777)
    } else {
        let status =
            with_environment(i, |e| e.status(&path))?.map_err(|e| os_error(i, &e, &path))?;
        let mode = with_environment(i, |e| e.mode(&path))?.map_err(|e| os_error(i, &e, &path))?;
        (status, mode)
    };
    let (size, modified) = (status.size, status.modified);
    let (device, inode) = status.identity.unwrap_or((0, 0));
    // The environment knows the mode, size, times and identity; the
    // other elements are there so they are where Python puts them.
    let whole = |t: f64| Value::Int(t.floor() as i128);
    let items = vec![
        Value::Int(mode.into()),
        Value::Int(inode.into()),
        Value::Int(device.into()),
        Value::Int(1),
        Value::Int(0),
        Value::Int(0),
        Value::Int(size.into()),
        whole(status.accessed),
        whole(modified),
        whole(status.changed),
    ];
    let mut shape = Shape::new(
        "os.stat_result",
        &[
            "st_mode", "st_ino", "st_dev", "st_nlink", "st_uid", "st_gid", "st_size", "st_atime",
            "st_mtime", "st_ctime",
        ],
    );
    shape.extra = vec![
        ("st_atime".into(), Value::Float(status.accessed)),
        ("st_mtime".into(), Value::Float(modified)),
        ("st_ctime".into(), Value::Float(status.changed)),
        (
            "st_mtime_ns".into(),
            Value::Int((modified * 1e9).round() as i128),
        ),
    ];
    named_tuples::make(i, items, std::rc::Rc::new(shape), None)
}

/// `os.walk(top)`, top down.
fn walk(i: &mut Interpreter, a: Arguments) -> Outcome {
    let top = arg(i, &a, 0, "top")?;
    let top = path_text(i, &top)?.to_string();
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
