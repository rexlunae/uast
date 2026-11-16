//! Running a Rust program's `main` in the evaluator.

use crate::library::helpers::{class_name, deref, result_of};
use crate::library::values::{Exit, Panic};
use crate::library::{RustHost, format};
use crate::{Dependency, Error, SourceFile, lower_crate, lower_crates};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use uast_eval::{Arguments, Interpreter, Value};

/// The parts of `core` written in Rust.
const PRELUDE: &str = include_str!("prelude/core.rs");

/// How a program ended, as a process would: its exit status, and what it
/// printed (unless the host passes it straight through).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Finished {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Runs the crate whose root file is `root` (its `main.rs` or `build.rs`),
/// reading it and the module files it declares through the host's
/// [`System`](crate::library::System). A panic ends it with status 101,
/// `process::exit` with its status, and an `Err` from `main` with 1, as a
/// compiled program would end; what the evaluator cannot run is an error.
pub fn run(root: &Path, host: RustHost) -> Result<Finished, Error> {
    run_crates(root, &[], host)
}

/// Runs the crate whose root file is `root` as [`run`] does, with the
/// crates it depends on: each a name, its root file and its features, a
/// dependency listed before the ones that use it.
pub fn run_crates(
    root: &Path,
    dependencies: &[(String, PathBuf, Vec<String>)],
    host: RustHost,
) -> Result<Finished, Error> {
    let mut host = host;
    let read = |host: &mut RustHost, path: &Path| -> Result<SourceFile, Error> {
        let path = host.resolve(&path.to_string_lossy());
        let text = read_text(host, &path)?;
        Ok(SourceFile {
            path: path.to_string_lossy().into_owned(),
            text,
            owns_directory: true,
        })
    };
    let file = read(&mut host, root)?;
    let mut crates = vec![];
    for (name, root, features) in dependencies {
        crates.push(Dependency {
            name: name.clone(),
            root: read(&mut host, root)?,
            features: features.clone(),
        });
    }
    run_source_with(file, &crates, host)
}

fn read_text(host: &mut RustHost, path: &Path) -> Result<String, Error> {
    let bytes = host
        .system
        .read(path)
        .map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
    String::from_utf8(bytes).map_err(|_| Error::new(format!("{}: not UTF-8", path.display())))
}

/// Runs the crate whose root is `file`.
pub fn run_source(file: SourceFile, host: RustHost) -> Result<Finished, Error> {
    run_source_with(file, &[], host)
}

/// Runs the crate whose root is `file`, with the crates it depends on.
pub fn run_source_with(
    file: SourceFile,
    dependencies: &[Dependency],
    host: RustHost,
) -> Result<Finished, Error> {
    let mut i = with_prelude(host)?;
    let program = lowered(&mut i, &file, dependencies)?;
    let ended = i.run(program).and_then(|module| {
        let main = match &module {
            Value::Map(m) => m.borrow().get_str("main"),
            _ => None,
        };
        match main {
            Some(main) => i.call(&main, Arguments::default()),
            None => Ok(Value::None),
        }
    });
    let status = match ended {
        Ok(v) => match result_of(&v) {
            Some(Err(e)) => {
                let shown =
                    format::debug(&mut i, &e, false, 0).unwrap_or_else(|_| "<error>".into());
                rust_host(&mut i).out(true, format!("Error: {shown}\n").as_bytes());
                1
            }
            _ => 0,
        },
        Err(e) => {
            let value = deref(&e.value);
            if let Some(p) = value.opaque::<Panic>() {
                panicked(&mut i, p, &e.trace, &file)?;
                101
            } else if let Some(x) = value.opaque::<Exit>() {
                x.0
            } else {
                let mut message = shown(&mut i, &e.value);
                if message.is_empty() {
                    message = e.message.clone();
                }
                let line = e.trace.first().map(|(_, at)| {
                    let at = (*at as usize).min(file.text.len());
                    file.text[..at].matches('\n').count() + 1
                });
                let place = match line {
                    Some(line) => format!("{}:{line}", file.path),
                    None => file.path.clone(),
                };
                return Err(Error::new(format!("{place}: {message}")));
            }
        }
    };
    let h = rust_host(&mut i);
    Ok(Finished {
        status,
        stdout: std::mem::take(&mut h.stdout),
        stderr: std::mem::take(&mut h.stderr),
    })
}

/// An interpreter for Rust, with the parts of `core` written in Rust.
pub(crate) fn with_prelude(host: RustHost) -> Result<Interpreter, Error> {
    let mut i = Interpreter::new(host);
    let prelude = lower_crate(
        &SourceFile {
            path: "<prelude>/core.rs".into(),
            text: PRELUDE.into(),
            owns_directory: true,
        },
        &mut |_| None,
    )?;
    let module = i
        .run(prelude)
        .map_err(|e| Error::new(format!("the prelude: {}", shown(&mut i, &e.value))))?;
    let h = rust_host(&mut i);
    h.prelude = Some(module);
    h.none = h.prelude_value("None").unwrap_or(Value::None);
    Ok(i)
}

/// The crate whose root is `file`, lowered with its dependencies, its
/// module files read through the host.
pub(crate) fn lowered(
    i: &mut Interpreter,
    file: &SourceFile,
    dependencies: &[Dependency],
) -> Result<uast_semantic::Program, Error> {
    let cfg = rust_host(i).cfg.clone();
    let mut files = |path: &str| -> Option<String> {
        let p = PathBuf::from(path);
        read_text(rust_host(i), &p).ok()
    };
    lower_crates(file, dependencies, &mut files, Some(&cfg))
}

/// What a panic leaving the program does: the hook the program set runs,
/// or the standard error is told where it happened and why. Nothing runs
/// while a panic unwinds here (no `Drop`, no `catch_unwind`), so it runs
/// as the panic leaves the program.
pub(crate) fn panicked(
    i: &mut Interpreter,
    p: &Panic,
    trace: &[(Option<Rc<str>>, u64)],
    file: &SourceFile,
) -> Result<(), Error> {
    match rust_host(i).panic_hook.clone() {
        Some(hook) => {
            let (path, line, col) = panic_place(p, trace, file);
            let made = rust_host(i).prelude_value("__panic_hook_info");
            let Some(made) = made else {
                return Err(Error::new("the prelude has no panic hook information"));
            };
            let ran = i
                .call(
                    &made,
                    Arguments::new(vec![
                        Value::str(&p.0),
                        Value::str(&path),
                        Value::Int(line),
                        Value::Int(col),
                    ]),
                )
                .and_then(|info| i.call(&hook, Arguments::new(vec![info])));
            if let Err(e) = ran {
                let shown = shown(i, &e.value);
                return Err(Error::new(format!(
                    "{}: the panic hook, for the panic `{}`: {shown}",
                    file.path, p.0
                )));
            }
        }
        None => {
            let place = p.1.as_deref().unwrap_or(&file.path);
            let message = format!("thread 'main' panicked at {place}:\n{}\n", p.0);
            rust_host(i).out(true, message.as_bytes());
        }
    }
    Ok(())
}

/// Where a panic was raised: the file, line and column its `panic!`
/// names, or else the place in the crate's root file the trace reaches.
fn panic_place(
    p: &Panic,
    trace: &[(Option<Rc<str>>, u64)],
    root: &SourceFile,
) -> (String, i128, i128) {
    if let Some(place) = &p.1 {
        let mut parts = place.rsplitn(3, ':');
        let column = parts.next().and_then(|c| c.parse().ok());
        let line = parts.next().and_then(|l| l.parse().ok());
        if let (Some(line), Some(column), Some(path)) = (line, column, parts.next()) {
            return (path.to_string(), line, column);
        }
    }
    let at = trace.first().map_or(0, |(_, at)| *at as usize);
    let before = &root.text[..at.min(root.text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.len() - before.rfind('\n').map_or(0, |n| n + 1) + 1;
    (root.path.clone(), line as i128, column as i128)
}

fn rust_host(i: &mut Interpreter) -> &mut RustHost {
    i.host_as::<RustHost>()
        .expect("a Rust program runs with the Rust host")
}

pub(crate) fn shown(i: &mut Interpreter, v: &Value) -> String {
    match class_name(v) {
        Some(_) => format::debug(i, v, false, 0).unwrap_or_else(|_| "<error>".into()),
        None => format::plain(v),
    }
}
