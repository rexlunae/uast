//! The `subprocess` module, running programs through the environment.

use crate::library::bytes_methods::{self, Handler};
use crate::library::done::Done;
use crate::library::encoding::Encoding;
use crate::library::error_mode::ErrorMode;
use crate::library::exceptions::Exceptions;
use crate::library::file_mode::FileMode;
use crate::library::file_opening::FileOpening;
use crate::library::format::py_str;
use crate::library::helpers::{Outcome, arg, fail, native, text};
use crate::library::modules::{module_of, os_error, with_environment};
use crate::library::os_module::variables;
use crate::library::popen_run::Ran;
use crate::library::py_file::PyFile;
use crate::library::sink::Sink;
use crate::library::{RunRequest, RunResult};
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, Class, ErrorKind, Exception, Interpreter, Map, Value};

const PIPE: i128 = -1;
const STDOUT: i128 = -2;
const DEVNULL: i128 = -3;

pub(crate) fn module(exceptions: &Exceptions) -> Map {
    let base = exceptions.classes["Exception"].clone();
    let error = class("SubprocessError", &base);
    let called = class("CalledProcessError", &error);
    let timeout = class("TimeoutExpired", &error);
    let run_called = called.clone();
    let output_called = called.clone();
    let call_called = called.clone();
    module_of(
        "subprocess",
        vec![
            ("PIPE", Value::Int(PIPE)),
            ("STDOUT", Value::Int(STDOUT)),
            ("DEVNULL", Value::Int(DEVNULL)),
            ("SubprocessError", Value::Class(error)),
            ("CalledProcessError", Value::Class(called)),
            ("TimeoutExpired", Value::Class(timeout)),
            (
                "run",
                native("run", move |i, a| {
                    let check = a.keyword("check").is_some_and(Value::truthy);
                    let done = launch(i, &a)?;
                    if check && done.status != 0 {
                        return Err(failed(&run_called, &done));
                    }
                    Ok(completed(&done))
                }),
            ),
            (
                "check_output",
                native("check_output", move |i, a| {
                    let mut a = a;
                    a.keywords.push(("stdout".into(), Value::Int(PIPE)));
                    let done = launch(i, &a)?;
                    if done.status != 0 {
                        return Err(failed(&output_called, &done));
                    }
                    Ok(done.stdout.clone())
                }),
            ),
            (
                "check_call",
                native("check_call", move |i, a| {
                    let done = launch(i, &a)?;
                    if done.status != 0 {
                        return Err(failed(&call_called, &done));
                    }
                    Ok(Value::Int(0))
                }),
            ),
            (
                "call",
                native("call", |i, a| {
                    let done = launch(i, &a)?;
                    Ok(Value::Int(done.status.into()))
                }),
            ),
            ("Popen", native("Popen", popen)),
        ],
    )
}

fn class(name: &str, base: &Rc<Class>) -> Rc<Class> {
    Rc::new(Class {
        name: name.into(),
        bases: vec![base.clone()],
        members: RefCell::new(Map::new()),
        constructor: "__init__".into(),
        resolution: Default::default(),
    })
}

fn completed(done: &Done) -> Value {
    let mut m = Map::new();
    m.insert_str("args", done.args.clone());
    m.insert_str("returncode", Value::Int(done.status.into()));
    m.insert_str("stdout", done.stdout.clone());
    m.insert_str("stderr", done.stderr.clone());
    let status = done.status;
    let args = done.args.clone();
    m.insert_str(
        "check_returncode",
        native("check_returncode", move |i, _| {
            if status == 0 {
                Ok(Value::None)
            } else {
                let shown = py_str(i, &args)?;
                Err(fail(
                    i,
                    ErrorKind::Runtime,
                    format!("Command '{shown}' returned non-zero exit status {status}."),
                ))
            }
        }),
    );
    Value::map(m)
}

fn failed(class: &Rc<Class>, done: &Done) -> Exception {
    let command = match &done.args {
        Value::Str(s) => s.to_string(),
        Value::List(l) => l
            .borrow()
            .iter()
            .map(|v| match v {
                Value::Str(s) => s.to_string(),
                _ => String::new(),
            })
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    };
    let message = format!(
        "Command '{command}' returned non-zero exit status {}.",
        done.status
    );
    let value = Exceptions::make(class, vec![Value::str(&message)]);
    if let Value::Object(o) = &value {
        let mut fields = o.fields.borrow_mut();
        fields.insert_str("returncode", Value::Int(done.status.into()));
        fields.insert_str("cmd", done.args.clone());
        fields.insert_str("output", done.stdout.clone());
        fields.insert_str("stdout", done.stdout.clone());
        fields.insert_str("stderr", done.stderr.clone());
    }
    let mut e = Exception::raised(value);
    e.message = message;
    e
}

fn sink(v: Option<&Value>) -> Sink {
    match v {
        None | Some(Value::None) => Sink::Through,
        Some(Value::Int(PIPE)) => Sink::Capture,
        Some(Value::Int(DEVNULL)) => Sink::Discard,
        Some(other) if other.opaque::<PyFile>().is_some() => Sink::File(other.clone()),
        Some(_) => Sink::Through,
    }
}

/// A program ready to run: what runs, and where its output goes.
pub(crate) struct Prepared {
    args: Value,
    request: RunRequest,
    /// Whether its errors go where its output does.
    merged: bool,
    stdout: Sink,
    stderr: Sink,
    /// How text is read and written, unless its streams are bytes.
    decoding: Option<(Encoding, Handler)>,
}

/// What a program is given to read: bytes as they are, text encoded as
/// its streams are (UTF-8 when they are bytes).
fn input_bytes(
    i: &mut Interpreter,
    input: &Value,
    decoding: Option<&(Encoding, Handler)>,
) -> Result<Vec<u8>, Exception> {
    match (input, decoding) {
        (Value::Bytes(b), _) => Ok(b.to_vec()),
        (v, Some((encoding, errors))) => {
            let s = text(i, v)?;
            bytes_methods::encode_with(i, &s, *encoding, errors)
        }
        (v, None) => Ok(text(i, v)?.as_bytes().to_vec()),
    }
}

/// What a program is given to read, from what was written to it in
/// turn: text written in pieces is encoded as one stream, so that an
/// encoding that starts with a byte-order mark gives one.
fn joined_input(
    i: &mut Interpreter,
    pieces: &[Value],
    decoding: Option<&(Encoding, Handler)>,
) -> Result<Vec<u8>, Exception> {
    if decoding.is_some() && pieces.iter().all(|p| matches!(p, Value::Str(_))) {
        let mut whole = String::new();
        for piece in pieces {
            whole.push_str(&text(i, piece)?);
        }
        // Nothing written is nothing. Text that comes to nothing is
        // nothing too, but for utf-8-sig, whose first write (even of
        // nothing) gives its mark, as in CPython.
        if whole.is_empty() {
            return Ok(match decoding {
                Some((Encoding::Utf8Sig, _)) if !pieces.is_empty() => b"\xef\xbb\xbf".to_vec(),
                _ => vec![],
            });
        }
        return input_bytes(i, &Value::str(whole), decoding);
    }
    let mut out = vec![];
    for piece in pieces {
        out.extend(input_bytes(i, piece, decoding)?);
    }
    Ok(out)
}

/// Runs the program the arguments describe.
fn launch(i: &mut Interpreter, a: &Arguments) -> Result<Done, Exception> {
    let prepared = prepare(i, a)?;
    let result = prepared.execute(i)?;
    prepared.deliver(i, result)
}

/// Reads what the arguments say of the program to run, running nothing.
fn prepare(i: &mut Interpreter, a: &Arguments) -> Result<Prepared, Exception> {
    let args = arg(i, a, 0, "args")?;
    let shell = a.keyword("shell").is_some_and(Value::truthy);
    let mut argv = vec![];
    match &args {
        Value::Str(s) if shell => {
            argv.extend(["/bin/sh".to_string(), "-c".to_string(), s.to_string()]);
        }
        Value::Str(s) => argv.push(s.to_string()),
        other => {
            for v in i.elements(other)? {
                argv.push(py_str(i, &v)?);
            }
            if shell && !argv.is_empty() {
                let command = argv.remove(0);
                argv.splice(0..0, ["/bin/sh".to_string(), "-c".to_string(), command]);
            }
        }
    }
    let cwd = match a.keyword("cwd") {
        Some(Value::None) | None => None,
        Some(v) => Some(py_str(i, v)?),
    };
    let variables = match a.keyword("env") {
        Some(Value::Map(m)) => {
            let entries: Vec<(Value, Value)> = m
                .borrow()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let mut out = vec![];
            for (k, v) in entries {
                out.push((py_str(i, &k)?, py_str(i, &v)?));
            }
            Some(out)
        }
        _ => Some(variables(i)?),
    };
    let capture = a.keyword("capture_output").is_some_and(Value::truthy);
    let stdout = if capture {
        Sink::Capture
    } else {
        sink(a.keyword("stdout"))
    };
    let merged = matches!(a.keyword("stderr"), Some(Value::Int(STDOUT)));
    let stderr = if capture {
        Sink::Capture
    } else {
        sink(a.keyword("stderr"))
    };
    // Checked before the program runs, so a bad codec runs nothing.
    // Output is bytes, as the program wrote it, unless text was asked for.
    let text_mode = ["text", "universal_newlines"]
        .iter()
        .any(|k| a.keyword(k).is_some_and(Value::truthy))
        || ["encoding", "errors"]
            .iter()
            .any(|k| a.keyword(k).is_some_and(|v| !matches!(v, Value::None)));
    // Text is decoded as `encoding` says (UTF-8 when it says nothing), with
    // `errors` handling what does not decode.
    let decoding = if text_mode {
        let encoding = match a.keyword("encoding") {
            None | Some(Value::None) => Encoding::Utf8,
            Some(v) => {
                let name = text(i, v)?;
                bytes_methods::encoding_named(i, &name)?
            }
        };
        let errors = match a.keyword("errors") {
            None | Some(Value::None) => Ok(ErrorMode::Strict),
            Some(v) => bytes_methods::handler_named(&text(i, v)?),
        };
        Some((encoding, errors))
    } else {
        None
    };
    let input = match a.keyword("input") {
        Some(Value::None) | None => None,
        Some(v) => Some(input_bytes(i, v, decoding.as_ref())?),
    };
    Ok(Prepared {
        args,
        request: RunRequest {
            argv,
            program: None,
            cwd,
            input: input.into(),
            variables,
        },
        merged,
        stdout,
        stderr,
        decoding,
    })
}

impl Prepared {
    /// Runs the program to its end.
    fn execute(&self, i: &mut Interpreter) -> Result<RunResult, Exception> {
        let result = with_environment(i, |e| e.run(&self.request))?;
        // The program may have written any file an open handle holds.
        if let Some(host) = i.host_as::<crate::library::python_host::PythonHost>() {
            host.changes.ran();
        }
        result.map_err(|e| os_error(i, &e, self.request.argv.first().map_or("", |s| s)))
    }

    /// Sends what the program wrote where it goes.
    fn deliver(self, i: &mut Interpreter, result: RunResult) -> Result<Done, Exception> {
        let RunResult {
            status,
            stdout: mut out,
            stderr: mut err,
        } = result;
        if self.merged {
            out.append(&mut err);
        }
        let stdout = deliver(i, self.stdout, out, false, self.decoding.as_ref())?;
        let stderr = if self.merged {
            Value::None
        } else {
            deliver(i, self.stderr, err, true, self.decoding.as_ref())?
        };
        Ok(Done {
            args: self.args,
            status,
            stdout,
            stderr,
        })
    }
}

/// Sends a stream where it goes; what was captured, or `None`. Captured
/// output is bytes, or in text mode text decoded as asked (with its line
/// endings made `\n`); a file gets the bytes as the program wrote them.
fn deliver(
    i: &mut Interpreter,
    to: Sink,
    raw: Vec<u8>,
    error: bool,
    decoding: Option<&(Encoding, Handler)>,
) -> Outcome {
    match to {
        Sink::Capture => match decoding {
            Some((encoding, errors)) => {
                let text = bytes_methods::decode_with(i, &raw, *encoding, errors)?;
                Ok(Value::str(text.replace("\r\n", "\n").replace('\r', "\n")))
            }
            None => Ok(Value::bytes(raw)),
        },
        Sink::Discard => Ok(Value::None),
        Sink::File(file) => {
            if let Some(file) = file.opaque::<PyFile>() {
                crate::library::file_methods::write_under(i, file, &raw)?;
            }
            Ok(Value::None)
        }
        Sink::Through => {
            let shown = String::from_utf8_lossy(&raw).into_owned();
            with_environment(i, |e| e.output(error, &shown))?;
            Ok(Value::None)
        }
    }
}

/// `Popen`: the program runs to completion when made, unless its input is
/// a pipe: then it runs when `communicate` gives that input (or `wait` or
/// `poll` gives none), in the directory and with the environment there
/// were when it was made. Its piped output is there to read once it has
/// run, and `communicate` and `wait` give what it did.
fn popen(i: &mut Interpreter, a: Arguments) -> Outcome {
    let object = Rc::new(RefCell::new(Map::new()));
    let piped_input = matches!(a.keyword("stdin"), Some(Value::Int(PIPE)));
    let mut prepared = prepare(i, &a)?;
    let decoding = prepared.decoding.clone();
    let ran = if piped_input {
        // It runs later where it would have run now.
        let here = with_environment(i, |e| e.current_dir())?;
        prepared.request.cwd = Some(match prepared.request.cwd.take() {
            Some(cwd) if cwd.starts_with('/') => cwd,
            Some(cwd) => format!("{here}/{cwd}"),
            None => here,
        });
        let mut m = object.borrow_mut();
        m.insert_str("args", prepared.args.clone());
        for name in ["returncode", "stdout", "stderr"] {
            m.insert_str(name, Value::None);
        }
        Ran::Pending(Box::new(prepared))
    } else {
        let result = prepared.execute(i)?;
        let done = prepared.deliver(i, result)?;
        finish(&object, done)
    };
    let ran = Rc::new(RefCell::new(ran));
    let written = Rc::new(RefCell::new(Vec::<Value>::new()));
    // The program's object holds these functions, so they hold it weakly.
    let finished = {
        let ran = ran.clone();
        let written = written.clone();
        let object = Rc::downgrade(&object);
        let decoding = decoding.clone();
        move |i: &mut Interpreter, input: Option<Value>| -> Result<(Value, Value, i32), Exception> {
            if let Ran::Done(out, err, status) = &*ran.borrow() {
                return Ok((out.clone(), err.clone(), *status));
            }
            // What was written to its `stdin` comes before what
            // `communicate` gives, which is encoded on its own, as CPython
            // encodes it (with a byte-order mark of its own).
            let pieces = written.borrow().clone();
            let mut given = joined_input(i, &pieces, decoding.as_ref())?;
            // Empty input is not written at all, as in CPython.
            if let Some(input) = input.filter(Value::truthy) {
                given.extend(joined_input(i, &[input], decoding.as_ref())?);
            }
            let input = given;
            let nothing = Ran::Done(Value::None, Value::None, 0);
            let Ran::Pending(mut prepared) = std::mem::replace(&mut *ran.borrow_mut(), nothing)
            else {
                unreachable!("a program that has run was returned above")
            };
            written.borrow_mut().clear();
            prepared.request.input = Some(input).into();
            let result = match prepared.execute(i) {
                Ok(result) => result,
                // It did not run, and may yet.
                Err(e) => {
                    *ran.borrow_mut() = Ran::Pending(prepared);
                    return Err(e);
                }
            };
            // It has run, whatever becomes of its output: it never runs
            // again.
            let status = result.status;
            *ran.borrow_mut() = Ran::Done(Value::None, Value::None, status);
            let object = object.upgrade();
            if let Some(object) = &object {
                object
                    .borrow_mut()
                    .insert_str("returncode", Value::Int(status.into()));
            }
            let done = prepared.deliver(i, result)?;
            let done = match &object {
                Some(object) => finish(object, done),
                None => Ran::Done(done.stdout, done.stderr, done.status),
            };
            let Ran::Done(out, err, status) = &done else {
                unreachable!("a program that ran is done")
            };
            let result = (out.clone(), err.clone(), *status);
            *ran.borrow_mut() = done;
            Ok(result)
        }
    };
    let finished = Rc::new(finished);
    let mut m = object.borrow_mut();
    m.insert_str("pid", Value::Int(1));
    let run = finished.clone();
    m.insert_str(
        "communicate",
        native("communicate", move |i, a| {
            let input = match a.positional.first().or_else(|| a.keyword("input")) {
                None | Some(Value::None) => None,
                Some(v) => Some(v.clone()),
            };
            let (out, err, _) = run(i, input)?;
            Ok(Value::tuple(vec![out, err]))
        }),
    );
    for name in ["wait", "poll"] {
        let run = finished.clone();
        m.insert_str(
            name,
            native(name, move |i, _| Ok(Value::Int(run(i, None)?.2.into()))),
        );
    }
    for name in ["kill", "terminate"] {
        m.insert_str(name, native(name, |_, _| Ok(Value::None)));
    }
    if piped_input {
        // Its input pipe: what is written is the program's input, and
        // closing it runs the program, whose output is then there to read.
        let mut pipe = Map::new();
        pipe.insert_str(
            "write",
            native("write", move |i, a| {
                let data = arg(i, &a, 0, "data")?;
                // What cannot be encoded fails here, where it was written.
                input_bytes(i, &data, decoding.as_ref())?;
                // As a file says: the characters of text, the bytes of bytes.
                let count = match &data {
                    Value::Str(s) => s.chars().count(),
                    Value::Bytes(b) => b.len(),
                    other => text(i, other)?.len(),
                };
                written.borrow_mut().push(data);
                Ok(Value::Int(count as i128))
            }),
        );
        pipe.insert_str("flush", native("flush", |_, _| Ok(Value::None)));
        let run = finished.clone();
        pipe.insert_str(
            "close",
            native("close", move |i, _| {
                run(i, None)?;
                Ok(Value::None)
            }),
        );
        m.insert_str("stdin", Value::map(pipe));
    }
    drop(m);
    Ok(Value::Map(object))
}

/// Puts on a `Popen` what its program did.
fn finish(object: &Rc<RefCell<Map>>, done: Done) -> Ran {
    let pipe = |binary: bool, buffer: String| {
        Value::Opaque(Rc::new(PyFile {
            path: "<pipe>".into(),
            mode: FileMode::stream(FileOpening::Read, binary),
            buffer: RefCell::new(crate::library::unread::Unread::new(buffer)),
            closed: RefCell::new(false),
            // Output captured as text has had its line endings made
            // `\n` already.
            endings: std::cell::Cell::new(crate::library::line_endings::LineEndings::Feed),
            stream: None,
            made: None,
            errors: RefCell::new(None),
            under: RefCell::new(None),
            encoding: std::cell::Cell::new(crate::library::encoding::Encoding::Utf8),
            encoding_name: RefCell::new("utf-8".into()),
            undecodable: RefCell::new(None),
            contents: RefCell::new(None),
            whole: RefCell::new(None),
            beyond: std::cell::Cell::new(0),
            marked: std::cell::Cell::new(false),
            past_mark: std::cell::Cell::new(false),
            end: std::cell::Cell::new(None),
            exact: std::cell::Cell::new(true),
            origin: std::cell::Cell::new(0),
            place: None,
            written: std::cell::Cell::new(0),
            met: std::cell::Cell::default(),
            seen: std::cell::Cell::new(0),
        }))
    };
    let reader = |v: &Value| match v {
        Value::Str(s) => pipe(false, s.to_string()),
        // A binary pipe's buffer holds one character per byte.
        Value::Bytes(b) => pipe(true, b.iter().map(|&c| char::from(c)).collect()),
        _ => Value::None,
    };
    let mut m = object.borrow_mut();
    m.insert_str("args", done.args);
    m.insert_str("returncode", Value::Int(done.status.into()));
    m.insert_str("stdout", reader(&done.stdout));
    m.insert_str("stderr", reader(&done.stderr));
    if m.get_str("stdin").is_none() {
        m.insert_str("stdin", Value::None);
    }
    Ran::Done(done.stdout, done.stderr, done.status)
}
