//! The `os` module.

use crate::library::environment::FileStatus;
use crate::library::helpers::{Outcome, arg, fail, integer, native, opt, path_text, text};
use crate::library::modules::{module_of, os_error, with_environment};
use crate::library::named_tuples::{self, Shape};
use crate::library::path_module::{self, join};
use crate::library::python_host::PythonHost;
use crate::library::{RunInput, RunRequest};
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Map, Value};

pub(crate) fn module(host: &mut PythonHost) -> Map {
    let mut environ = Map::data();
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
            ("defpath", Value::str("/bin:/usr/bin")),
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
                    let follow = a.keyword("follow_symlinks").is_none_or(Value::truthy);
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
            ("access", native("access", access)),
            ("walk", native("walk", walk)),
            // Given as `followlinks`, `walk` lists a link to a directory
            // among the files, as `Path.walk` wants by default.
            (
                "_walk_symlinks_as_files",
                crate::library::builtins::plain_class_of(host, WALK_SYMLINKS_AS_FILES),
            ),
            ("utime", native("utime", utime)),
            ("chmod", native("chmod", chmod)),
            // `_create(path, mode, exclusive)`: makes an empty file with the
            // permission bits `mode` (less the umask), or leaves one that is
            // there unless `exclusive`. The interpreter has no file
            // descriptors; this is what pathlib's `touch` does with
            // `os.open`.
            ("_create", native("_create", create)),
            // Leaving at once: the run ends with the status, and nothing
            // the program kept for its end runs.
            ("_exit", native("_exit", leave)),
            // A program taking this one's place: `execv(path, argv)`, with
            // the environment given last for the `e` ones. The `p` ones
            // name a program to be found on the path, which whatever runs
            // it does.
            ("execv", native("execv", |i, a| exec(i, &a, false))),
            ("execvp", native("execvp", |i, a| exec(i, &a, false))),
            ("execve", native("execve", |i, a| exec(i, &a, true))),
            ("execvpe", native("execvpe", |i, a| exec(i, &a, true))),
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

/// `os.execv(path, argv)` and its kin: the program at `path` takes this
/// one's place. Nothing here can be replaced by another program, so it is
/// run as a program this one starts is: told the name `argv` gives it,
/// with the environment as the program has left it (or the one given,
/// when `given`), reading on from this program's standard input. What it
/// writes goes where this program's output goes, and this program then
/// ends with its status, running nothing more of its own.
fn exec(i: &mut Interpreter, a: &Arguments, given: bool) -> Outcome {
    let path = arg(i, a, 0, "path")?;
    let path = path_text(i, &path)?.to_string();
    let args = arg(i, a, 1, "argv")?;
    let mut argv = vec![];
    for v in i.elements(&args)? {
        argv.push(path_text(i, &v)?.to_string());
    }
    if argv.is_empty() {
        return Err(fail(i, ErrorKind::Value, "execv() arg 2 must not be empty"));
    }
    let variables = if given {
        let env = arg(i, a, 2, "env")?;
        let entries: Vec<(Value, Value)> = match &env {
            Value::Map(m) => m
                .borrow()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            other => {
                let items = i.member(other, "items")?;
                let items = i.call(&items, Arguments::default())?;
                let mut out = vec![];
                for item in i.elements(&items)? {
                    let pair = i.elements(&item)?;
                    if let [k, v] = pair.as_slice() {
                        out.push((k.clone(), v.clone()));
                    }
                }
                out
            }
        };
        let mut out = vec![];
        for (k, v) in entries {
            out.push((text(i, &k)?.to_string(), text(i, &v)?.to_string()));
        }
        out
    } else {
        variables(i)?
    };
    // The program run is the one at `path`, told the name `argv` gives
    // it, and it reads on from this program's input.
    let request = RunRequest {
        argv,
        program: Some(path.clone()),
        cwd: None,
        input: RunInput::Inherited,
        variables: Some(variables),
    };
    let ran = match with_environment(i, |e| e.run(&request))? {
        Ok(ran) => ran,
        Err(e) => return Err(os_error(i, &e, &path)),
    };
    with_environment(i, |e| {
        e.output_bytes(false, &ran.stdout);
        e.output_bytes(true, &ran.stderr);
    })?;
    // A program a signal ended leaves the status a shell gives for it.
    let status = if ran.status < 0 {
        128 - ran.status
    } else {
        ran.status
    };
    // The program that took this one's place has ended, and nothing of
    // this one is left to run: no handler, `finally` or exit function.
    Err(Exception::ended(status.into()))
}

/// `os._exit`: the program ends where it is with the status given, with
/// none of what it left to run on its way out.
fn leave(i: &mut Interpreter, a: Arguments) -> Outcome {
    let status = arg(i, &a, 0, "status")?;
    Err(Exception::ended(integer(i, &status)?))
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
            nanoseconds: None,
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
    let (accessed_ns, modified_ns, changed_ns) = status.times_ns();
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
        ("st_atime_ns".into(), Value::Int(accessed_ns)),
        ("st_mtime_ns".into(), Value::Int(modified_ns)),
        ("st_ctime_ns".into(), Value::Int(changed_ns)),
    ];
    named_tuples::make(i, items, std::rc::Rc::new(shape), None)
}

/// The name of the class `os._walk_symlinks_as_files` is.
const WALK_SYMLINKS_AS_FILES: &str = "_walk_symlinks_as_files";

/// `os.walk(top, topdown=True, onerror=None, followlinks=False)`: each
/// directory under `top` with the names of its directories and its other
/// files. A link to a directory is listed with the directories but not
/// entered unless `followlinks`; given `os._walk_symlinks_as_files` it is
/// listed with the files. `onerror` is called with the `OSError` of a
/// directory that cannot be listed.
fn walk(i: &mut Interpreter, a: Arguments) -> Outcome {
    let top = arg(i, &a, 0, "top")?;
    let top = path_text(i, &top)?.to_string();
    let top_down = a.get(1, "topdown").is_none_or(Value::truthy);
    let on_error = opt(&a, 2, "onerror");
    let follow = a
        .get(3, "followlinks")
        .cloned()
        .unwrap_or(Value::Bool(false));
    let links_as_files = matches!(&follow, Value::Class(c) if &*c.name == WALK_SYMLINKS_AS_FILES);
    let follow = !links_as_files && follow.truthy();
    let mut out = vec![];
    walk_into(
        i,
        &top,
        top_down,
        on_error.as_ref(),
        follow,
        links_as_files,
        &mut out,
    )?;
    Ok(Value::list(out))
}

fn walk_into(
    i: &mut Interpreter,
    dir: &str,
    top_down: bool,
    on_error: Option<&Value>,
    follow: bool,
    links_as_files: bool,
    out: &mut Vec<Value>,
) -> Result<(), Exception> {
    let names = match with_environment(i, |e| e.list_dir(dir))? {
        Ok(names) => names,
        Err(e) => {
            if let Some(on_error) = on_error {
                let error = os_error(i, &e, dir).value;
                i.call(on_error, Arguments::new(vec![error]))?;
            }
            return Ok(());
        }
    };
    let mut dirs = vec![];
    let mut files = vec![];
    let mut enter = vec![];
    for name in names {
        let full = join(&[dir.to_string(), name.clone()]);
        let is_dir = with_environment(i, |e| e.is_dir(&full))?;
        let is_link = is_dir && with_environment(i, |e| e.is_link(&full))?;
        if is_dir && !(is_link && links_as_files) {
            if !is_link || follow {
                enter.push(full);
            }
            dirs.push(name);
        } else {
            files.push(name);
        }
    }
    let entry = Value::tuple(vec![
        Value::str(dir),
        Value::list(dirs.into_iter().map(Value::str).collect()),
        Value::list(files.into_iter().map(Value::str).collect()),
    ]);
    let mut after = None;
    if top_down {
        out.push(entry);
    } else {
        after = Some(entry);
    }
    for sub in enter {
        walk_into(i, &sub, top_down, on_error, follow, links_as_files, out)?;
    }
    out.extend(after);
    Ok(())
}

/// `os.utime(path, times=None, *, ns=None)`: sets the access and
/// modification times, to now when neither `times` nor `ns` is given.
fn utime(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?.to_string();
    let seconds = |v: &Value| match v {
        Value::Int(n) => Some(*n as f64),
        Value::Float(f) => Some(*f),
        _ => None,
    };
    let pair = |v: &Value| match v {
        Value::Tuple(items) if items.len() == 2 => Some((items[0].clone(), items[1].clone())),
        _ => None,
    };
    let times = opt(&a, 1, "times");
    let ns = a
        .keyword("ns")
        .filter(|v| !matches!(v, Value::None))
        .cloned();
    if times.is_some() && ns.is_some() {
        return Err(crate::library::helpers::fail(
            i,
            uast_eval::ErrorKind::Value,
            "utime: you may specify either 'times' or 'ns' but not both",
        ));
    }
    let (accessed, modified) = if let Some(times) = times {
        match pair(&times).and_then(|(x, y)| Some((seconds(&x)?, seconds(&y)?))) {
            Some(t) => t,
            None => {
                return Err(crate::library::helpers::fail(
                    i,
                    uast_eval::ErrorKind::Type,
                    "utime: 'times' must be either a tuple of two numbers or None",
                ));
            }
        }
    } else if let Some(ns) = ns {
        let Some((x, y)) = pair(&ns) else {
            return Err(crate::library::helpers::fail(
                i,
                uast_eval::ErrorKind::Type,
                "utime: 'ns' must be a tuple of two ints",
            ));
        };
        let mut exact = vec![];
        for v in [x, y] {
            // An int, or an object of a class deriving from int; CPython
            // takes nothing else here, not even an object with __index__.
            if let Some(n) = crate::library::helpers::int_value(i, &v) {
                exact.push(n);
                continue;
            }
            let kind = crate::library::builtins::type_of(i, &v);
            let name = match i.member(&kind, "__name__") {
                Ok(Value::Str(name)) => name.to_string(),
                _ => v.kind_name().to_string(),
            };
            let message = match v {
                Value::Float(_) => format!("'{name}' object cannot be interpreted as an integer"),
                _ => format!("unsupported operand type(s) for divmod(): '{name}' and 'int'"),
            };
            return Err(crate::library::helpers::fail(
                i,
                uast_eval::ErrorKind::Type,
                message,
            ));
        }
        // Nanoseconds are set exactly, not through seconds as a float.
        return match with_environment(i, |e| e.set_times_ns(&path, exact[0], exact[1]))? {
            Ok(()) => Ok(Value::None),
            Err(e) => Err(os_error(i, &e, &path)),
        };
    } else {
        let now = with_environment(i, |e| e.now())?;
        (now, now)
    };
    if !accessed.is_finite() || !modified.is_finite() {
        return Err(crate::library::helpers::fail(
            i,
            uast_eval::ErrorKind::Value,
            "utime: times must be finite numbers",
        ));
    }
    match with_environment(i, |e| e.set_times(&path, accessed, modified))? {
        Ok(()) => Ok(Value::None),
        Err(e) => Err(os_error(i, &e, &path)),
    }
}

/// `os.chmod(path, mode)`: sets a file's permission bits.
fn chmod(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?.to_string();
    let mode = match arg(i, &a, 1, "mode")? {
        Value::Int(n) => u32::try_from(n).map_err(|_| {
            crate::library::helpers::fail(i, uast_eval::ErrorKind::Overflow, "mode is out of range")
        })?,
        Value::Bool(b) => u32::from(b),
        other => {
            let kind = crate::library::builtins::type_of(i, &other);
            let name = match i.member(&kind, "__name__") {
                Ok(Value::Str(name)) => name.to_string(),
                _ => other.kind_name().to_string(),
            };
            return Err(crate::library::helpers::fail(
                i,
                uast_eval::ErrorKind::Type,
                format!("'{name}' object cannot be interpreted as an integer"),
            ));
        }
    };
    match with_environment(i, |e| e.set_mode(&path, mode))? {
        Ok(()) => Ok(Value::None),
        Err(e) => Err(os_error(i, &e, &path)),
    }
}

/// `os._create(path, mode, exclusive)`: see where it is bound.
fn create(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?.to_string();
    let mode = match arg(i, &a, 1, "mode")? {
        Value::Int(n) => u32::try_from(n).unwrap_or(0o666) & 0o7777,
        _ => 0o666,
    };
    let exclusive = arg(i, &a, 2, "exclusive")?.truthy();
    match with_environment(i, |e| e.create_file(&path, mode, exclusive))? {
        Ok(()) => Ok(Value::None),
        Err(e) => Err(os_error(i, &e, &path)),
    }
}

/// `access(path, mode, *, follow_symlinks=True, effective_ids=False)`:
/// whether `path` is there (`F_OK`) and can be read (`R_OK`), written
/// (`W_OK`) and run or searched (`X_OK`) by this process, as the
/// environment answers. A mode with other bits is refused, as `access(2)`
/// refuses it.
fn access(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?;
    let mode = arg(i, &a, 1, "mode")?;
    let mode = crate::library::sys_module::index(i, &mode)?;
    let follow = a.keyword("follow_symlinks").is_none_or(Value::truthy);
    let effective = a.keyword("effective_ids").is_some_and(Value::truthy);
    if !(0..=7).contains(&mode) {
        return Ok(Value::Bool(false));
    }
    let allowed = with_environment(i, |e| e.access(&path, mode as u32, follow, effective))?;
    Ok(Value::Bool(allowed))
}
