//! The methods of open files.

use crate::library::helpers::{Outcome, arg, fail, integer, method, opt, text};
use crate::library::py_file::PyFile;
use crate::library::python_host::PythonHost;
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Value};

/// A file for standard output (1) or error (2).
pub(crate) fn stream(number: u8) -> Value {
    Value::Opaque(Rc::new(PyFile {
        path: if number == 1 { "<stdout>" } else { "<stderr>" }.into(),
        writing: true,
        append: true,
        buffer: RefCell::new(String::new()),
        closed: RefCell::new(false),
        stream: Some(number),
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
    let body: fn(&mut Interpreter, &Value, &PyFile, Arguments) -> Outcome = match name {
        "read" => |i, _, f, a| {
            open(i, f)?;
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
            Ok(Value::str(taken))
        },
        "readline" => |i, _, f, _| {
            open(i, f)?;
            Ok(Value::str(f.next_line().unwrap_or_default()))
        },
        "readlines" => |i, _, f, _| {
            open(i, f)?;
            let mut out = vec![];
            while let Some(line) = f.next_line() {
                out.push(Value::str(line));
            }
            Ok(Value::list(out))
        },
        "write" => |i, _, f, a| {
            open(i, f)?;
            let v = arg(i, &a, 0, "s")?;
            let s = text(i, &v)?;
            write(i, f, &s)?;
            Ok(Value::Int(s.chars().count() as i128))
        },
        "writelines" => |i, _, f, a| {
            open(i, f)?;
            let v = arg(i, &a, 0, "lines")?;
            for line in i.elements(&v)? {
                let s = text(i, &line)?;
                write(i, f, &s)?;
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

fn open(i: &mut Interpreter, f: &PyFile) -> Result<(), Exception> {
    if *f.closed.borrow() {
        return Err(fail(i, ErrorKind::Value, "I/O operation on closed file."));
    }
    Ok(())
}

fn write(i: &mut Interpreter, f: &PyFile, s: &str) -> Result<(), Exception> {
    if !f.writing {
        return Err(fail(i, ErrorKind::Os, "not writable"));
    }
    match f.stream {
        Some(n) => {
            if let Some(host) = i.host_as::<PythonHost>() {
                host.environment.output(n == 2, s);
            }
        }
        None => f.buffer.borrow_mut().push_str(s),
    }
    Ok(())
}

fn close(i: &mut Interpreter, f: &PyFile) -> Result<(), Exception> {
    if f.closed.replace(true) || !f.writing || f.stream.is_some() {
        return Ok(());
    }
    let contents = std::mem::take(&mut *f.buffer.borrow_mut());
    let result = match i.host_as::<PythonHost>() {
        Some(host) => host
            .environment
            .write(&f.path, contents.as_bytes(), f.append),
        None => return Err(fail(i, ErrorKind::Os, "no file system")),
    };
    result.map_err(|e| fail(i, ErrorKind::Os, format!("{}: {e}", f.path)))
}
