//! Running a Rust program's `main` in the evaluator.

use crate::library::helpers::{class_name, deref, result_of};
use crate::library::values::{Exit, Panic};
use crate::library::{RustHost, format};
use crate::{Error, SourceFile, lower_crate, lower_crate_for};
use std::path::{Path, PathBuf};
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
    let mut host = host;
    let root = host.resolve(&root.to_string_lossy());
    let text = read_text(&mut host, &root)?;
    let file = SourceFile {
        path: root.to_string_lossy().into_owned(),
        text,
        owns_directory: true,
    };
    run_source(file, host)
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
    {
        let h = rust_host(&mut i);
        h.prelude = Some(module);
        h.none = h.prelude_value("None").unwrap_or(Value::None);
    }
    let program = {
        let cfg = rust_host(&mut i).cfg.clone();
        let mut files = |path: &str| -> Option<String> {
            let p = PathBuf::from(path);
            read_text(rust_host(&mut i), &p).ok()
        };
        lower_crate_for(&file, &mut files, Some(&cfg))?
    };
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
                let message = format!("thread 'main' panicked at {}:\n{}\n", file.path, p.0);
                rust_host(&mut i).out(true, message.as_bytes());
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

fn rust_host(i: &mut Interpreter) -> &mut RustHost {
    i.host_as::<RustHost>()
        .expect("a Rust program runs with the Rust host")
}

fn shown(i: &mut Interpreter, v: &Value) -> String {
    match class_name(v) {
        Some(_) => format::debug(i, v, false, 0).unwrap_or_else(|_| "<error>".into()),
        None => format::plain(v),
    }
}
