//! The `shutil` module: finding programs, and copying, moving and removing
//! files and trees, through the environment.

use crate::library::helpers::{Outcome, arg, fail, native, opt, path_text, text};
use crate::library::modules::{module_of, os_error, with_environment};
use crate::library::os_module::variable;
use crate::library::path_module::{absolute, join, normpath, split};
use std::io;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Map, Value};

/// Where programs are looked for when `PATH` is not set.
const DEFAULT_PATH: &str = "/bin:/usr/bin";

/// How much `copyfileobj` asks its source for at a time, when it is not
/// told.
const COPY_BUFSIZE: i128 = 64 * 1024;

pub(crate) fn module() -> Map {
    module_of(
        "shutil",
        vec![
            ("which", native("which", which)),
            (
                "copyfile",
                native("copyfile", |i, a| copy(i, a, false, None)),
            ),
            ("copy", native("copy", |i, a| copy(i, a, true, Some(false)))),
            (
                "copy2",
                native("copy2", |i, a| copy(i, a, true, Some(true))),
            ),
            (
                "copymode",
                native("copymode", |i, a| copy_metadata(i, a, false)),
            ),
            (
                "copystat",
                native("copystat", |i, a| copy_metadata(i, a, true)),
            ),
            ("copyfileobj", native("copyfileobj", copyfileobj)),
            ("COPY_BUFSIZE", Value::Int(COPY_BUFSIZE)),
            ("copytree", native("copytree", copytree)),
            ("rmtree", native("rmtree", rmtree)),
            ("move", native("move", move_)),
        ],
    )
}

fn path_arg(
    i: &mut Interpreter,
    a: &Arguments,
    at: usize,
    name: &str,
) -> Result<String, Exception> {
    let v = arg(i, a, at, name)?;
    Ok(path_text(i, &v)?.to_string())
}

/// `dst`, or the name of `src` inside it when it is a directory.
fn into(i: &mut Interpreter, src: &str, dst: &str) -> Result<String, Exception> {
    if with_environment(i, |e| e.is_dir(dst))? {
        let name = split(src.trim_end_matches('/')).1;
        Ok(join(&[dst.to_string(), name]))
    } else {
        Ok(dst.to_string())
    }
}

/// Runs `f` on the environment, turning an I/O error into Python's for
/// `path`.
fn io<T>(
    i: &mut Interpreter,
    path: &str,
    f: impl FnOnce(&mut dyn crate::library::Environment) -> io::Result<T>,
) -> Result<T, Exception> {
    with_environment(i, f)?.map_err(|e| os_error(i, &e, path))
}

/// `which(cmd, mode, path)`: the first program called `cmd` on the search
/// path, or `None`.
fn which(i: &mut Interpreter, a: Arguments) -> Outcome {
    let command = path_arg(i, &a, 0, "cmd")?;
    if command.contains('/') {
        let found = with_environment(i, |e| e.is_executable(&command))?;
        return Ok(if found {
            Value::str(command)
        } else {
            Value::None
        });
    }
    let search = match opt(&a, 2, "path") {
        Some(v) => path_text(i, &v)?.to_string(),
        None => variable(i, "PATH")?.unwrap_or_else(|| DEFAULT_PATH.into()),
    };
    for directory in search.split(':') {
        let directory = if directory.is_empty() { "." } else { directory };
        let candidate = join(&[directory.to_string(), command.clone()]);
        if with_environment(i, |e| e.is_executable(&candidate))? {
            return Ok(Value::str(candidate));
        }
    }
    Ok(Value::None)
}

fn copy_file(i: &mut Interpreter, src: &str, dst: &str) -> Result<(), Exception> {
    let contents = io(i, src, |e| e.read(src))?;
    io(i, dst, |e| e.write(dst, &contents, false))?;
    // A handle open on what was copied over reads the copy.
    let place = absolute(i, dst)?;
    if let Some(host) = i.host_as::<crate::library::python_host::PythonHost>() {
        host.changes.wrote(&place);
    }
    Ok(())
}

/// Gives `dst` the permission bits of `src`, and with `times` its
/// modification time too.
fn keep(i: &mut Interpreter, src: &str, dst: &str, times: bool) -> Result<(), Exception> {
    // The time first, while `dst` can still be opened however the times
    // need: the permission bits copied may take that away.
    if times {
        io(i, dst, |e| e.copy_times(src, dst))?;
    }
    io(i, dst, |e| e.copy_mode(src, dst))
}

/// `copyfile(src, dst)`, or with `into_directory`, `copy` and `copy2`,
/// which copy into `dst` when it is a directory. `metadata` is what is
/// kept besides the contents: nothing (`None`), the permission bits
/// (`false`), or those and the modification time (`true`). Gives where it
/// copied to.
fn copy(
    i: &mut Interpreter,
    a: Arguments,
    into_directory: bool,
    metadata: Option<bool>,
) -> Outcome {
    let src = path_arg(i, &a, 0, "src")?;
    let mut dst = path_arg(i, &a, 1, "dst")?;
    if into_directory {
        dst = into(i, &src, &dst)?;
    }
    copy_file(i, &src, &dst)?;
    if let Some(times) = metadata {
        keep(i, &src, &dst, times)?;
    }
    Ok(Value::str(dst))
}

/// `copymode(src, dst)`, or with `times`, `copystat(src, dst)`.
fn copy_metadata(i: &mut Interpreter, a: Arguments, times: bool) -> Outcome {
    let src = path_arg(i, &a, 0, "src")?;
    let dst = path_arg(i, &a, 1, "dst")?;
    keep(i, &src, &dst, times)?;
    Ok(Value::None)
}

/// `copytree(src, dst, symlinks, ignore, copy_function, ignore_dangling_symlinks, dirs_exist_ok)`.
fn copytree(i: &mut Interpreter, a: Arguments) -> Outcome {
    let src = path_arg(i, &a, 0, "src")?;
    let dst = path_arg(i, &a, 1, "dst")?;
    let links = a.get(2, "symlinks").is_some_and(Value::truthy);
    let ignore = opt(&a, 3, "ignore");
    let copier = opt(&a, 4, "copy_function");
    let exist_ok = a.get(6, "dirs_exist_ok").is_some_and(Value::truthy);
    if !exist_ok && with_environment(i, |e| e.exists(&dst))? {
        let error = io::Error::from(io::ErrorKind::AlreadyExists);
        return Err(os_error(i, &error, &dst));
    }
    tree(i, &src, &dst, links, ignore.as_ref(), copier.as_ref())?;
    Ok(Value::str(dst))
}

/// Copies the tree at `src` to `dst`: symbolic links as links when `links`
/// (else what they point to), each file with `copier` when given (else as
/// `copy2` does), leaving out the names `ignore` gives for a directory.
fn tree(
    i: &mut Interpreter,
    src: &str,
    dst: &str,
    links: bool,
    ignore: Option<&Value>,
    copier: Option<&Value>,
) -> Result<(), Exception> {
    let names = io(i, src, |e| e.list_dir(src))?;
    let ignored = match ignore {
        Some(f) => {
            let listed = Value::list(names.iter().map(Value::str).collect());
            let skip = i.call(f, Arguments::new(vec![Value::str(src), listed]))?;
            let mut out = vec![];
            for v in i.elements(&skip)? {
                out.push(text(i, &v)?.to_string());
            }
            out
        }
        None => vec![],
    };
    if !with_environment(i, |e| e.is_dir(dst))? {
        io(i, dst, |e| e.make_dir(dst))?;
    }
    for name in names.iter().filter(|n| !ignored.contains(n)) {
        let from = join(&[src.to_string(), name.clone()]);
        let to = join(&[dst.to_string(), name.clone()]);
        if links && with_environment(i, |e| e.is_link(&from))? {
            let target = io(i, &from, |e| e.read_link(&from))?;
            io(i, &to, |e| e.symlink(&target, &to))?;
        } else if with_environment(i, |e| e.is_dir(&from))? {
            tree(i, &from, &to, links, ignore, copier)?;
        } else if let Some(copier) = copier {
            i.call(
                copier,
                Arguments::new(vec![Value::str(&from), Value::str(&to)]),
            )?;
        } else {
            copy_file(i, &from, &to)?;
            keep(i, &from, &to, true)?;
        }
    }
    io(i, dst, |e| e.copy_mode(src, dst))
}

/// `copyfileobj(fsrc, fdst, length=0)`: what `fsrc.read` gives, `length` at
/// a time, is handed to `fdst.write` until a read gives nothing. Either may
/// be any object with that method, so the copy goes through the methods.
fn copyfileobj(i: &mut Interpreter, a: Arguments) -> Outcome {
    let source = arg(i, &a, 0, "fsrc")?;
    let target = arg(i, &a, 1, "fdst")?;
    let length = match opt(&a, 2, "length") {
        Some(length) if i.truth(&length)? => length,
        _ => Value::Int(COPY_BUFSIZE),
    };
    let read = i.member(&source, "read")?;
    let write = i.member(&target, "write")?;
    loop {
        let part = i.call(&read, Arguments::new(vec![length.clone()]))?;
        if !i.truth(&part)? {
            return Ok(Value::None);
        }
        i.call(&write, Arguments::new(vec![part]))?;
    }
}

/// `rmtree(path, ignore_errors)`. A symbolic link inside the tree is
/// removed, not followed; the tree itself must not be one.
fn rmtree(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = path_arg(i, &a, 0, "path")?;
    let ignore_errors = a.get(1, "ignore_errors").is_some_and(Value::truthy);
    let removed = if with_environment(i, |e| e.is_link(&path))? {
        Err(fail(
            i,
            ErrorKind::Os,
            "Cannot call rmtree on a symbolic link",
        ))
    } else {
        remove_tree(i, &path)
    };
    match removed {
        Err(_) if ignore_errors => Ok(Value::None),
        other => other.map(|()| Value::None),
    }
}

fn remove_tree(i: &mut Interpreter, path: &str) -> Result<(), Exception> {
    let names = io(i, path, |e| e.list_dir(path))?;
    for name in names {
        let full = join(&[path.to_string(), name]);
        let (link, directory) = with_environment(i, |e| (e.is_link(&full), e.is_dir(&full)))?;
        if directory && !link {
            remove_tree(i, &full)?;
        } else {
            io(i, &full, |e| e.remove(&full))?;
        }
    }
    let removed = with_environment(i, |e| e.remove_dir(path))?;
    // An environment that keeps no empty directories has none left to remove.
    match removed {
        Err(_) if !with_environment(i, |e| e.exists(path))? => Ok(()),
        other => other.map_err(|e| os_error(i, &e, path)),
    }
}

/// Whether `dst` is `src` or inside it.
fn within(i: &mut Interpreter, src: &str, dst: &str) -> Result<bool, Exception> {
    let src = normpath(&absolute(i, src)?);
    let dst = normpath(&absolute(i, dst)?);
    let src = format!("{}/", src.trim_end_matches('/'));
    let dst = format!("{}/", dst.trim_end_matches('/'));
    Ok(dst.starts_with(&src))
}

/// `move(src, dst)`: into `dst` when it is a directory, where nothing of
/// that name may be yet. Where renaming fails (across file systems) it
/// copies and then removes the source. Gives where it went.
fn move_(i: &mut Interpreter, a: Arguments) -> Outcome {
    let src = path_arg(i, &a, 0, "src")?;
    let dst = path_arg(i, &a, 1, "dst")?;
    let target = into(i, &src, &dst)?;
    if target != dst && with_environment(i, |e| e.exists(&target) || e.is_link(&target))? {
        return Err(fail(
            i,
            ErrorKind::Os,
            format!("Destination path '{target}' already exists"),
        ));
    }
    let directory = with_environment(i, |e| e.is_dir(&src) && !e.is_link(&src))?;
    if directory && within(i, &src, &target)? {
        return Err(fail(
            i,
            ErrorKind::Os,
            format!("Cannot move a directory '{src}' into itself '{target}'."),
        ));
    }
    if with_environment(i, |e| e.rename(&src, &target))?.is_ok() {
        return Ok(Value::str(target));
    }
    if with_environment(i, |e| e.is_link(&src))? {
        let link = io(i, &src, |e| e.read_link(&src))?;
        io(i, &target, |e| e.symlink(&link, &target))?;
        io(i, &src, |e| e.remove(&src))?;
    } else if directory {
        tree(i, &src, &target, true, None, None)?;
        remove_tree(i, &src)?;
    } else {
        copy_file(i, &src, &target)?;
        keep(i, &src, &target, true)?;
        io(i, &src, |e| e.remove(&src))?;
    }
    Ok(Value::str(target))
}
