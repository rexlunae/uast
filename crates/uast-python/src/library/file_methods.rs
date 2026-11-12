//! The methods of open files.

use crate::library::Environment;
use crate::library::helpers::{Outcome, arg, fail, integer, method, opt, text};
use crate::library::modules::os_error;
use crate::library::py_file::PyFile;
use crate::library::python_host::PythonHost;
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Value};

/// A file for standard output (1) or error (2).
pub(crate) fn stream(number: u8) -> Value {
    stream_of(number, false)
}

/// Standard input (0), output (1) or error (2), as text or as the bytes
/// under it (`sys.stdout.buffer`).
fn stream_of(number: u8, binary: bool) -> Value {
    Value::Opaque(Rc::new(PyFile {
        path: match number {
            0 => "<stdin>",
            1 => "<stdout>",
            _ => "<stderr>",
        }
        .into(),
        writing: number != 0,
        binary,
        buffer: RefCell::new(String::new()),
        closed: RefCell::new(false),
        stream: Some(number),
        own: false,
        made: None,
        errors: RefCell::new(None),
        under: RefCell::new(None),
        encoding: crate::library::encoding::Encoding::Utf8,
        encoding_name: "utf-8".into(),
    }))
}

/// The method `name` of the file `value`, bound to it.
pub(crate) fn member(value: &Value, name: &str) -> Option<Value> {
    if name == "name" {
        return value.opaque::<PyFile>().map(|f| Value::str(&f.path));
    }
    if name == "closed" {
        return value
            .opaque::<PyFile>()
            .map(|f| Value::Bool(*f.closed.borrow()));
    }
    // What a text stream says of itself; text is always UTF-8 here.
    let file = value.opaque::<PyFile>()?;
    match name {
        "encoding" if !file.binary => return Some(Value::Str(file.encoding_name.clone())),
        "errors" if !file.binary => {
            if let Some(given) = &*file.errors.borrow() {
                return Some(Value::Str(given.clone()));
            }
            return Some(Value::str(if file.stream == Some(2) {
                "backslashreplace"
            } else {
                "strict"
            }));
        }
        "line_buffering" if !file.binary => return Some(Value::Bool(false)),
        "newlines" if !file.binary => return Some(Value::None),
        "mode" => {
            let mode = match (file.writing, file.binary) {
                (true, true) => "wb",
                (true, false) => "w",
                (false, true) => "rb",
                (false, false) => "r",
            };
            return Some(Value::str(mode));
        }
        // The bytes under a standard stream.
        "buffer" if !file.binary => return file.stream.map(|n| file.under_stream(n)),
        _ => {}
    }
    let body: fn(&mut Interpreter, &Value, &PyFile, Arguments) -> Outcome = match name {
        "read" => |i, _, f, a| {
            open(i, f)?;
            fill(i, f);
            let mut buffer = f.buffer.borrow_mut();
            let size = match opt(&a, 0, "size") {
                Some(v) => usize::try_from(integer(i, &v)?).ok(),
                None => None,
            };
            let taken = match size {
                Some(n) => {
                    let end = buffer
                        .char_indices()
                        .nth(n)
                        .map_or(buffer.len(), |(b, _)| b);
                    buffer.drain(..end).collect()
                }
                None => std::mem::take(&mut *buffer),
            };
            Ok(f.read_value(taken))
        },
        "readline" => |i, _, f, _| {
            open(i, f)?;
            fill(i, f);
            Ok(f.read_value(f.next_line().unwrap_or_default()))
        },
        "readlines" => |i, _, f, _| {
            open(i, f)?;
            fill(i, f);
            let mut out = vec![];
            while let Some(line) = f.next_line() {
                out.push(f.read_value(line));
            }
            Ok(Value::list(out))
        },
        "write" => |i, _, f, a| {
            open(i, f)?;
            let v = arg(i, &a, 0, "s")?;
            let (bytes, count) = payload(i, f, &v)?;
            write(i, f, &bytes)?;
            Ok(Value::Int(count as i128))
        },
        "writelines" => |i, _, f, a| {
            open(i, f)?;
            let v = arg(i, &a, 0, "lines")?;
            for line in i.elements(&v)? {
                let (bytes, _) = payload(i, f, &line)?;
                write(i, f, &bytes)?;
            }
            Ok(Value::None)
        },
        "flush" => |_, _, _, _| Ok(Value::None),
        "close" | "__exit__" => |i, _, f, _| {
            close(i, f)?;
            // `__exit__` returning false lets an exception through.
            Ok(Value::Bool(false))
        },
        "__enter__" => |_, r, _, _| Ok(r.clone()),
        "isatty" => |_, _, _, _| Ok(Value::Bool(false)),
        "readable" => |i, _, f, _| {
            open(i, f)?;
            Ok(Value::Bool(!f.writing))
        },
        "writable" => |i, _, f, _| {
            open(i, f)?;
            Ok(Value::Bool(f.writing))
        },
        "seekable" => |i, _, f, _| {
            open(i, f)?;
            Ok(Value::Bool(f.stream.is_none()))
        },
        // A standard stream's bytes, taken from under the text stream,
        // which is then done with.
        "detach" => |i, _, f, _| {
            open(i, f)?;
            match f.stream {
                Some(n) if !f.binary => {
                    f.closed.replace(true);
                    Ok(f.under_stream(n))
                }
                _ => Err(fail(i, ErrorKind::Unsupported, "detach")),
            }
        },
        // A text stream's encoding and error handling: text is UTF-8 here
        // whatever is asked, so there is nothing to change.
        "reconfigure" => |i, _, f, a| {
            if f.binary {
                return Err(fail(
                    i,
                    ErrorKind::Attribute,
                    "'_io.BufferedWriter' object has no attribute 'reconfigure'",
                ));
            }
            if let Some(encoding) = a.keyword("encoding")
                && !matches!(encoding, Value::None)
            {
                let encoding = text(i, encoding)?;
                crate::library::bytes_methods::encoding_named(i, &encoding)?;
            }
            if let Some(errors) = a.keyword("errors")
                && !matches!(errors, Value::None)
            {
                let errors = text(i, errors)?;
                f.errors.replace(Some(errors));
            }
            Ok(Value::None)
        },
        "fileno" => |_, _, f, _| Ok(Value::Int(i128::from(f.stream.unwrap_or(3)))),
        _ => return None,
    };
    Some(method(name, value, move |i, r, a| {
        let Some(f) = r.opaque::<PyFile>() else {
            unreachable!()
        };
        body(i, r, f, a)
    }))
}

impl PyFile {
    /// The binary stream under standard stream `n`, made the first time.
    fn under_stream(&self, n: u8) -> Value {
        self.under
            .borrow_mut()
            .get_or_insert_with(|| stream_of(n, true))
            .clone()
    }

    /// For standard input with nothing left to read: what the environment
    /// has next, as bytes (one character each) or as UTF-8 text.
    pub(crate) fn fill_from(&self, environment: &mut dyn Environment) {
        if self.stream != Some(0) || !self.buffer.borrow().is_empty() {
            return;
        }
        let read = environment.input();
        let mut buffer = self.buffer.borrow_mut();
        if self.binary {
            buffer.extend(read.iter().map(|&b| char::from(b)));
        } else {
            // As CPython reads it on POSIX: line endings kept as they are.
            buffer.push_str(&String::from_utf8_lossy(&read));
        }
    }

    /// What was read, as the file gives it: bytes for a binary file, whose
    /// text holds one character per byte, and text otherwise.
    pub(crate) fn read_value(&self, taken: String) -> Value {
        if self.binary {
            Value::bytes(taken.chars().map(|c| c as u32 as u8).collect::<Vec<u8>>())
        } else {
            Value::str(taken)
        }
    }

    /// Takes the next line, with its ending, from what is left to read.
    pub(crate) fn next_line(&self) -> Option<String> {
        let mut buffer = self.buffer.borrow_mut();
        if buffer.is_empty() || self.writing {
            return None;
        }
        let end = buffer.find('\n').map_or(buffer.len(), |n| n + 1);
        Some(buffer.drain(..end).collect())
    }
}

/// Standard input's next input, when there is nothing left to read.
fn fill(i: &mut Interpreter, f: &PyFile) {
    if let Some(host) = i.host_as::<PythonHost>() {
        f.fill_from(host.environment.as_mut());
    }
}

fn open(i: &mut Interpreter, f: &PyFile) -> Result<(), Exception> {
    if *f.closed.borrow() {
        return Err(fail(i, ErrorKind::Value, "I/O operation on closed file."));
    }
    Ok(())
}

/// What writing `v` to `f` writes, and the count `write` gives back:
/// bytes to a binary file, text to any other.
fn payload(i: &mut Interpreter, f: &PyFile, v: &Value) -> Result<(Vec<u8>, usize), Exception> {
    match (f.binary, v) {
        (true, Value::Bytes(b)) => Ok((b.to_vec(), b.len())),
        (false, Value::Str(s)) => Ok((text_bytes(i, f, s)?, s.chars().count())),
        (true, other) => Err(fail(
            i,
            ErrorKind::Type,
            format!(
                "a bytes-like object is required, not '{}'",
                other.kind_name()
            ),
        )),
        (false, other) => {
            let s = text(i, other)?;
            Ok((text_bytes(i, f, &s)?, s.chars().count()))
        }
    }
}

/// `s` in the text file's encoding, with its error handling.
fn text_bytes(i: &mut Interpreter, f: &PyFile, s: &str) -> Result<Vec<u8>, Exception> {
    use crate::library::bytes_methods::{encode_with, handler_named};
    use crate::library::error_mode::ErrorMode;
    let errors = match &*f.errors.borrow() {
        Some(name) => handler_named(name),
        None => Ok(ErrorMode::Strict),
    };
    encode_with(i, s, f.encoding, &errors)
}

fn write(i: &mut Interpreter, f: &PyFile, s: &[u8]) -> Result<(), Exception> {
    if !f.writing {
        return Err(fail(i, ErrorKind::Os, "not writable"));
    }
    match f.stream {
        Some(n) => {
            if let Some(host) = i.host_as::<PythonHost>() {
                if f.binary {
                    host.environment.output_bytes(n == 2, s);
                } else {
                    host.environment.output(n == 2, &String::from_utf8_lossy(s));
                }
            }
        }
        None => {
            let written = match i.host_as::<PythonHost>() {
                Some(host) if f.own => host.environment.write_own(&f.path, s, true, f.made),
                Some(host) => host.environment.write(&f.path, s, true),
                None => return Err(fail(i, ErrorKind::Os, "no file system")),
            };
            written.map_err(|e| os_error(i, &e, &f.path))?;
        }
    }
    Ok(())
}

fn close(_: &mut Interpreter, f: &PyFile) -> Result<(), Exception> {
    f.closed.replace(true);
    Ok(())
}
