//! The `os.path` module, for POSIX paths.

use crate::library::FileStatus;
use crate::library::helpers::{Outcome, arg, fail, native, opt, path_text};
use crate::library::modules::{module_of, os_error, with_environment};
use crate::library::path_time::Time;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Map, Value};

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
        ("splitroot", |p| {
            let (root, rest) = splitroot(&p[0]);
            Value::tuple(vec![Value::str(""), Value::str(root), Value::str(rest)])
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
        ("defpath", Value::str("/bin:/usr/bin")),
        ("supports_unicode_filenames", Value::Bool(false)),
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
    entries.push(("lexists", native("lexists", |i, a| test(i, a, Test::Entry))));
    entries.push(("isdir", native("isdir", |i, a| test(i, a, Test::Directory))));
    entries.push(("isfile", native("isfile", |i, a| test(i, a, Test::File))));
    entries.push(("islink", native("islink", |i, a| test(i, a, Test::Link))));
    entries.push(("ismount", native("ismount", ismount)));
    entries.push((
        "isjunction",
        native("isjunction", |_, _| Ok(Value::Bool(false))),
    ));
    entries.push((
        "isdevdrive",
        native("isdevdrive", |_, _| Ok(Value::Bool(false))),
    ));
    entries.push(("commonprefix", native("commonprefix", commonprefix)));
    entries.push(("commonpath", native("commonpath", commonpath)));
    entries.push(("expandvars", native("expandvars", expandvars)));
    entries.push(("samefile", native("samefile", samefile)));
    entries.push(("getsize", native("getsize", getsize)));
    entries.push((
        "getatime",
        native("getatime", |i, a| time(i, a, Time::Accessed)),
    ));
    entries.push((
        "getctime",
        native("getctime", |i, a| time(i, a, Time::Changed)),
    ));
    entries.push(("abspath", native("abspath", abspath)));
    entries.push(("realpath", native("realpath", realpath)));
    entries.push(("relpath", native("relpath", relpath)));
    entries.push(("expanduser", native("expanduser", expanduser)));
    entries.push((
        "getmtime",
        native("getmtime", |i, a| time(i, a, Time::Modified)),
    ));
    module_of("posixpath", entries)
}

fn strings(i: &mut Interpreter, a: &Arguments) -> Result<Vec<String>, Exception> {
    let mut out = vec![];
    for v in &a.positional {
        out.push(path_text(i, v)?.to_string());
    }
    if out.is_empty() {
        let path = arg(i, a, 0, "path")?;
        out.push(path_text(i, &path)?.to_string());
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
    /// There, as a file or as a symbolic link (followed or not).
    Entry,
    Directory,
    File,
    Link,
}

fn test(i: &mut Interpreter, a: Arguments, test: Test) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?;
    with_environment(i, |e| {
        Value::Bool(match test {
            Test::Exists => e.exists(&path),
            Test::Entry => e.exists(&path) || e.is_link(&path),
            Test::Directory => e.is_dir(&path),
            Test::File => e.exists(&path) && !e.is_dir(&path),
            Test::Link => e.is_link(&path),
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
    let path = path_text(i, &path)?;
    Ok(Value::str(absolute(i, &path)?))
}

/// The path with every symbolic link in it followed, as the system would
/// follow them. A link that leads back to itself is left as it is, unless
/// `strict`, when that, or a path that is not there, is an error.
fn realpath(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?;
    let strict = opt(&a, 1, "strict").is_some_and(|s| s.truthy());
    let mut seen = std::collections::HashSet::new();
    // Not normalized first: a link must be followed before a `..` after
    // it is taken, as the system does.
    let start = if path.starts_with('/') {
        path.to_string()
    } else {
        let cwd = with_environment(i, |e| e.current_dir())?;
        join(&[cwd, path.to_string()])
    };
    let resolved = resolve_links(i, &start, &mut seen, strict)?;
    if strict && !with_environment(i, |e| e.exists(&resolved))? {
        let e = std::io::Error::from(std::io::ErrorKind::NotFound);
        return Err(os_error(i, &e, &path));
    }
    Ok(Value::str(resolved))
}

/// `path` (absolute, not normalized) with its links followed, each
/// component in turn, so that a `..` after a link leaves the directory the
/// link leads to; `seen` holds the links being followed, to tell a loop.
fn resolve_links(
    i: &mut Interpreter,
    path: &str,
    seen: &mut std::collections::HashSet<String>,
    strict: bool,
) -> Result<String, Exception> {
    let mut resolved = String::from("/");
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    for (at, part) in parts.iter().enumerate() {
        match *part {
            "." => continue,
            ".." => {
                resolved = split(&resolved).0;
                if resolved.is_empty() {
                    resolved = "/".into();
                }
                continue;
            }
            _ => {}
        }
        let next = join(&[resolved.clone(), part.to_string()]);
        if !with_environment(i, |e| e.is_link(&next))? {
            resolved = next;
            continue;
        }
        if !seen.insert(next.clone()) {
            if strict {
                let e = std::io::Error::from_raw_os_error(40);
                return Err(os_error(i, &e, &next));
            }
            // A loop: the rest is joined as it is.
            let rest: Vec<String> = parts[at..].iter().map(|p| p.to_string()).collect();
            let mut all = vec![resolved];
            all.extend(rest);
            return Ok(join(&all));
        }
        let target = match with_environment(i, |e| e.read_link(&next))? {
            Ok(target) => target,
            Err(e) => return Err(os_error(i, &e, &next)),
        };
        // An absolute target replaces what is resolved so far.
        let target = join(&[resolved.clone(), target]);
        resolved = resolve_links(i, &target, seen, strict)?;
        seen.remove(&next);
    }
    Ok(resolved)
}

fn relpath(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?;
    let start = match opt(&a, 1, "start") {
        Some(s) => path_text(i, &s)?.to_string(),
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
    let path = path_text(i, &path)?;
    if !(path.as_ref() == "~" || path.starts_with("~/")) {
        return Ok(Value::str(&*path));
    }
    let home = crate::library::os_module::variable(i, "HOME")?;
    Ok(Value::str(match home {
        Some(home) => format!("{}{}", home.trim_end_matches('/'), &path[1..]),
        None => path.to_string(),
    }))
}

/// What `stat` tells of `path`, or the `OSError` it raises.
fn status(i: &mut Interpreter, path: &str) -> Result<FileStatus, Exception> {
    match with_environment(i, |e| e.status(path))? {
        Ok(status) => Ok(status),
        Err(e) => Err(os_error(i, &e, path)),
    }
}

/// `getatime`, `getmtime` and `getctime`.
fn time(i: &mut Interpreter, a: Arguments, which: Time) -> Outcome {
    let path = arg(i, &a, 0, "filename")?;
    let path = path_text(i, &path)?;
    let status = status(i, &path)?;
    Ok(Value::Float(which.of(&status)))
}

/// `posixpath.splitroot`'s root and the rest: exactly two leading slashes
/// are kept, as POSIX allows; one or three and more are one root.
fn splitroot(path: &str) -> (&str, &str) {
    if !path.starts_with('/') {
        ("", path)
    } else if path.starts_with("//") && !path.starts_with("///") {
        ("//", &path[2..])
    } else {
        ("/", &path[1..])
    }
}

/// The strings of a sequence argument.
fn sequence(i: &mut Interpreter, a: &Arguments, name: &str) -> Result<Vec<String>, Exception> {
    let list = arg(i, a, 0, name)?;
    let mut out = vec![];
    for v in i.elements(&list)? {
        out.push(path_text(i, &v)?.to_string());
    }
    Ok(out)
}

/// `commonprefix(list)`: the longest leading run of characters every
/// string shares, whether or not it ends at a separator.
fn commonprefix(i: &mut Interpreter, a: Arguments) -> Outcome {
    let paths = sequence(i, &a, "m")?;
    let (Some(low), Some(high)) = (paths.iter().min(), paths.iter().max()) else {
        return Ok(Value::str(""));
    };
    let shared: String = low
        .chars()
        .zip(high.chars())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c)
        .collect();
    Ok(Value::str(shared))
}

/// `commonpath(paths)`: the longest sub-path every path shares, by whole
/// components.
fn commonpath(i: &mut Interpreter, a: Arguments) -> Outcome {
    let paths = sequence(i, &a, "paths")?;
    let Some(first) = paths.first() else {
        return Err(fail(
            i,
            ErrorKind::Value,
            "commonpath() arg is an empty sequence",
        ));
    };
    let absolute = first.starts_with('/');
    if paths.iter().any(|p| p.starts_with('/') != absolute) {
        return Err(fail(
            i,
            ErrorKind::Value,
            "Can't mix absolute and relative paths",
        ));
    }
    let parts: Vec<Vec<&str>> = paths
        .iter()
        .map(|p| {
            p.split('/')
                .filter(|c| !c.is_empty() && *c != ".")
                .collect()
        })
        .collect();
    let low = parts.iter().min().expect("one path at least");
    let high = parts.iter().max().expect("one path at least");
    let shared = low.iter().zip(high).take_while(|(a, b)| a == b).count();
    let prefix = if absolute { "/" } else { "" };
    Ok(Value::str(format!("{prefix}{}", low[..shared].join("/"))))
}

/// `expandvars(path)`: `$name` and `${name}` replaced by the environment's
/// value; a name not set, or a `$` not starting one, is left as it is.
fn expandvars(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?;
    if !path.contains('$') {
        return Ok(Value::str(&*path));
    }
    let variables = crate::library::os_module::variables(i)?;
    let lookup = |name: &str| variables.iter().find(|(k, _)| k == name).map(|(_, v)| v);
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut rest: &str = &path;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let (name, taken) = match after.strip_prefix('{') {
            Some(braced) => match braced.find('}') {
                Some(end) => (&braced[..end], end + 2),
                // Unclosed: CPython's pattern takes the rest, unexpanded.
                None => ("", after.len()),
            },
            None => {
                let end = after.find(|c: char| !word(c)).unwrap_or(after.len());
                (&after[..end], end)
            }
        };
        match lookup(name).filter(|_| !name.is_empty()) {
            Some(value) => {
                out.push_str(value);
                rest = &after[taken..];
            }
            // Not set: the `$` and the name stay as they are.
            None => {
                out.push_str(&rest[at..at + 1 + taken]);
                rest = &after[taken..];
            }
        }
    }
    out.push_str(rest);
    Ok(Value::str(out))
}

/// `ismount(path)`, as CPython decides it: an existing path, not a
/// symbolic link, on another device than its parent or the same file as
/// it (the root). Where the environment cannot tell files apart, only
/// the root is one.
fn ismount(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "path")?;
    let path = path_text(i, &path)?;
    if with_environment(i, |e| e.is_link(&path))? {
        return Ok(Value::Bool(false));
    }
    // A `..` steps back only from a directory that is there, as the
    // system resolves it: `/missing/..` names nothing.
    let mut prefix = String::new();
    for part in path.split('/') {
        if part == ".." && !prefix.is_empty() && !with_environment(i, |e| e.is_dir(&prefix))? {
            return Ok(Value::Bool(false));
        }
        prefix.push_str(part);
        prefix.push('/');
    }
    // The root is one, whatever the environment can tell of it.
    if absolute(i, &path)? == "/" {
        return Ok(Value::Bool(true));
    }
    let parent = join(&[path.to_string(), "..".into()]);
    let (Ok(own), Ok(up)) = with_environment(i, |e| (e.status(&path), e.status(&parent)))? else {
        return Ok(Value::Bool(false));
    };
    Ok(Value::Bool(match (own.identity, up.identity) {
        (Some((device, inode)), Some((up_device, up_inode))) => {
            device != up_device || inode == up_inode
        }
        _ => absolute(i, &path)? == "/",
    }))
}

/// `samefile(a, b)`: whether both name the same existing file (same
/// device and inode, through links). Where the environment cannot tell
/// files apart, the same absolute path.
fn samefile(i: &mut Interpreter, a: Arguments) -> Outcome {
    let first = arg(i, &a, 0, "f1")?;
    let second = arg(i, &a, 1, "f2")?;
    let (first, second) = (path_text(i, &first)?, path_text(i, &second)?);
    let one = status(i, &first)?;
    let two = status(i, &second)?;
    Ok(Value::Bool(match (one.identity, two.identity) {
        (Some(one), Some(two)) => one == two,
        _ => absolute(i, &first)? == absolute(i, &second)?,
    }))
}

/// `getsize(path)`: the size `stat` gives, without reading the file.
fn getsize(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "filename")?;
    let path = path_text(i, &path)?;
    Ok(Value::Int(status(i, &path)?.size.into()))
}
