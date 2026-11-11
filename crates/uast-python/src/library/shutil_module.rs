//! The `shutil` module: finding programs, and copying, moving and removing
//! files and trees, through the environment.

use crate::library::helpers::{Outcome, arg, native, opt, text};
use crate::library::modules::{module_of, os_error, with_environment};
use crate::library::os_module::variable;
use crate::library::path_module::{join, split};
use uast_eval::{Arguments, Exception, Interpreter, Map, Value};

/// Where programs are looked for when `PATH` is not set.
const DEFAULT_PATH: &str = "/bin:/usr/bin";

pub(crate) fn module() -> Map {
    module_of(
        "shutil",
        vec![
            ("which", native("which", which)),
            ("copyfile", native("copyfile", |i, a| copy(i, a, false))),
            ("copy", native("copy", |i, a| copy(i, a, true))),
            ("copy2", native("copy2", |i, a| copy(i, a, true))),
            ("copymode", native("copymode", |_, _| Ok(Value::None))),
            ("copystat", native("copystat", |_, _| Ok(Value::None))),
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
    Ok(text(i, &v)?.to_string())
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
        Some(v) => text(i, &v)?.to_string(),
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
    let contents = with_environment(i, |e| e.read(src))?.map_err(|e| os_error(i, &e, src))?;
    with_environment(i, |e| e.write(dst, &contents, false))?.map_err(|e| os_error(i, &e, dst))
}

/// `copyfile(src, dst)`, or with `into_directory`, `copy(src, dst)`, which
/// copies into `dst` when it is a directory. Gives where it copied to.
fn copy(i: &mut Interpreter, a: Arguments, into_directory: bool) -> Outcome {
    let src = path_arg(i, &a, 0, "src")?;
    let mut dst = path_arg(i, &a, 1, "dst")?;
    if into_directory {
        dst = into(i, &src, &dst)?;
    }
    copy_file(i, &src, &dst)?;
    Ok(Value::str(dst))
}

/// `copytree(src, dst, symlinks, ignore, copy_function, ignore_dangling_symlinks, dirs_exist_ok)`.
fn copytree(i: &mut Interpreter, a: Arguments) -> Outcome {
    let src = path_arg(i, &a, 0, "src")?;
    let dst = path_arg(i, &a, 1, "dst")?;
    let ignore = opt(&a, 3, "ignore");
    let exist_ok = a.get(6, "dirs_exist_ok").is_some_and(Value::truthy);
    if !exist_ok && with_environment(i, |e| e.exists(&dst))? {
        let error = std::io::Error::from(std::io::ErrorKind::AlreadyExists);
        return Err(os_error(i, &error, &dst));
    }
    tree(i, &src, &dst, ignore.as_ref())?;
    Ok(Value::str(dst))
}

fn tree(
    i: &mut Interpreter,
    src: &str,
    dst: &str,
    ignore: Option<&Value>,
) -> Result<(), Exception> {
    let names = with_environment(i, |e| e.list_dir(src))?.map_err(|e| os_error(i, &e, src))?;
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
        with_environment(i, |e| e.make_dir(dst))?.map_err(|e| os_error(i, &e, dst))?;
    }
    for name in names.iter().filter(|n| !ignored.contains(n)) {
        let from = join(&[src.to_string(), name.clone()]);
        let to = join(&[dst.to_string(), name.clone()]);
        if with_environment(i, |e| e.is_dir(&from))? {
            tree(i, &from, &to, ignore)?;
        } else {
            copy_file(i, &from, &to)?;
        }
    }
    Ok(())
}

/// `rmtree(path, ignore_errors)`.
fn rmtree(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = path_arg(i, &a, 0, "path")?;
    let ignore_errors = a.get(1, "ignore_errors").is_some_and(Value::truthy);
    match remove_tree(i, &path) {
        Err(_) if ignore_errors => Ok(Value::None),
        other => other.map(|()| Value::None),
    }
}

fn remove_tree(i: &mut Interpreter, path: &str) -> Result<(), Exception> {
    let names = with_environment(i, |e| e.list_dir(path))?.map_err(|e| os_error(i, &e, path))?;
    for name in names {
        let full = join(&[path.to_string(), name]);
        if with_environment(i, |e| e.is_dir(&full))? {
            remove_tree(i, &full)?;
        } else {
            with_environment(i, |e| e.remove(&full))?.map_err(|e| os_error(i, &e, &full))?;
        }
    }
    let removed = with_environment(i, |e| e.remove_dir(path))?;
    // An environment that keeps no empty directories has none left to remove.
    match removed {
        Err(_) if !with_environment(i, |e| e.exists(path))? => Ok(()),
        other => other.map_err(|e| os_error(i, &e, path)),
    }
}

/// `move(src, dst)`: into `dst` when it is a directory. Where renaming
/// fails (across file systems) it copies and then removes the source.
/// Gives where it went.
fn move_(i: &mut Interpreter, a: Arguments) -> Outcome {
    let src = path_arg(i, &a, 0, "src")?;
    let dst = path_arg(i, &a, 1, "dst")?;
    let dst = into(i, &src, &dst)?;
    if with_environment(i, |e| e.rename(&src, &dst))?.is_ok() {
        return Ok(Value::str(dst));
    }
    if !with_environment(i, |e| e.exists(&src))? {
        let error = std::io::Error::from(std::io::ErrorKind::NotFound);
        return Err(os_error(i, &error, &src));
    }
    if with_environment(i, |e| e.is_dir(&src))? {
        tree(i, &src, &dst, None)?;
        remove_tree(i, &src)?;
    } else {
        copy_file(i, &src, &dst)?;
        with_environment(i, |e| e.remove(&src))?.map_err(|e| os_error(i, &e, &src))?;
    }
    Ok(Value::str(dst))
}
