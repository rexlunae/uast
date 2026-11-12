//! What a program reads and changes outside itself: `std::env`,
//! `std::process`, `std::fs`, `std::path` and `std::io`, all through the
//! host's environment, working directory and [`System`].

use crate::library::helpers::*;
use crate::library::system::Run;
use crate::library::values::*;
use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use uast_eval::{Arguments, Interpreter, Native, Value};
mod command_value;
pub use command_value::CommandValue;
mod child_value;
pub use child_value::ChildValue;
mod child_stdin;
pub use child_stdin::ChildStdin;
mod output_value;
pub use output_value::OutputValue;
mod file_value;
pub use file_value::FileValue;
mod std_stream;
pub use std_stream::StdStream;
mod dir_entry;
pub use dir_entry::DirEntry;
mod metadata_value;
pub use metadata_value::MetadataValue;

fn io_error(kind: &str, message: impl Into<String>) -> Value {
    Value::Opaque(Rc::new(IoError {
        kind: kind.to_string(),
        message: message.into(),
        code: None,
    }))
}

fn path_arg(i: &mut Interpreter, a: &Arguments, at: usize) -> PathBuf {
    let p = text(&arg(a, at)).unwrap_or_default();
    host(i).resolve(&p)
}

/// The functions of `std::env`.
pub(crate) fn env(name: &str) -> Option<Value> {
    Some(match name {
        "var" | "var_os" => {
            let os = name == "var_os";
            Native::value(name, move |i, a| {
                let key = text(&arg(&a, 0)).unwrap_or_default();
                let found = host(i).variable(&key);
                Ok(match (found, os) {
                    (Some(v), true) => some(i, string(v)),
                    (None, true) => {
                        // A `None` of its own, which knows its default.
                        let none = variant(i, "None", vec![]);
                        set_default(&none, string(""));
                        none
                    }
                    (Some(v), false) => ok(i, string(v)),
                    (None, false) => {
                        let e = host(i)
                            .prelude_value("VarError")
                            .map(|e| i.member(&e, "NotPresent"));
                        let e = match e {
                            Some(e) => e?,
                            None => return Err(wrong(i, "the prelude has no VarError")),
                        };
                        let e = err(i, e);
                        set_default(&e, string(""));
                        e
                    }
                })
            })
        }
        "vars" | "vars_os" => Native::value(name, |i, _| {
            let pairs: Vec<Value> = host(i)
                .env
                .iter()
                .map(|(k, v)| Value::tuple(vec![string(k.clone()), string(v.clone())]))
                .collect();
            Ok(crate::library::iterators::iter_of(i, pairs))
        }),
        "args" | "args_os" => Native::value(name, |i, _| {
            let args: Vec<Value> = host(i).args.iter().map(|a| string(a.clone())).collect();
            Ok(crate::library::iterators::iter_of(i, args))
        }),
        "current_dir" => Native::value(name, |i, _| {
            let cwd = host(i).cwd.clone();
            Ok(ok(i, path_value(cwd)))
        }),
        "set_current_dir" => Native::value(name, |i, a| {
            let p = path_arg(i, &a, 0);
            host(i).cwd = p;
            Ok(ok(i, Value::None))
        }),
        "set_var" => Native::value(name, |i, a| {
            let (k, v) = (
                text(&arg(&a, 0)).unwrap_or_default(),
                text(&arg(&a, 1)).unwrap_or_default(),
            );
            host(i).set_variable(&k, Some(v));
            Ok(Value::None)
        }),
        "remove_var" => Native::value(name, |i, a| {
            let k = text(&arg(&a, 0)).unwrap_or_default();
            host(i).set_variable(&k, None);
            Ok(Value::None)
        }),
        "temp_dir" => Native::value(name, |i, _| {
            let t = host(i).variable("TMPDIR").unwrap_or_else(|| "/tmp".into());
            Ok(path_value(t))
        }),
        _ => return None,
    })
}

/// `std::env::consts`.
pub(crate) fn env_const(name: &str) -> Option<Value> {
    Some(Value::str(match name {
        "OS" => std::env::consts::OS,
        "ARCH" => std::env::consts::ARCH,
        "FAMILY" => std::env::consts::FAMILY,
        "EXE_SUFFIX" => std::env::consts::EXE_SUFFIX,
        "EXE_EXTENSION" => std::env::consts::EXE_EXTENSION,
        "DLL_SUFFIX" => std::env::consts::DLL_SUFFIX,
        "DLL_EXTENSION" => std::env::consts::DLL_EXTENSION,
        "DLL_PREFIX" => std::env::consts::DLL_PREFIX,
        _ => return None,
    }))
}

/// The functions of `std::process`.
pub(crate) fn process(name: &str) -> Option<Value> {
    Some(match name {
        "exit" => Native::value(name, |_, a| {
            let code = int_of(&arg(&a, 0)).unwrap_or(0) as i32;
            Err(uast_eval::Exception::raised(Value::Opaque(Rc::new(Exit(
                code,
            )))))
        }),
        "abort" => Native::value(name, |_, _| Err(panic("the process aborted"))),
        "id" => Native::value(name, |_, _| Ok(Value::Int(std::process::id() as i128))),
        _ => return None,
    })
}

/// `Command::new(program)`.
pub(crate) fn command(program: String) -> Value {
    Value::Opaque(Rc::new(CommandValue {
        program,
        args: RefCell::new(vec![]),
        env: RefCell::new(vec![]),
        clear: RefCell::new(false),
        cwd: RefCell::new(None),
        stdout: RefCell::new(None),
        stderr: RefCell::new(None),
    }))
}

fn strings_of(i: &mut Interpreter, v: &Value) -> Result<Vec<String>, uast_eval::Exception> {
    let items = crate::library::iterators::collect_all(i, v)?;
    Ok(items.iter().map(|x| text(x).unwrap_or_default()).collect())
}

pub(crate) fn command_method(
    i: &mut Interpreter,
    receiver: &Value,
    name: &str,
    a: Arguments,
) -> Outcome {
    let v = deref(receiver);
    let Some(c) = v.opaque::<CommandValue>() else {
        return Err(wrong(i, "a Command method of something else"));
    };
    match name {
        "arg" => c
            .args
            .borrow_mut()
            .push(text(&arg(&a, 0)).unwrap_or_default()),
        "args" => {
            let more = strings_of(i, &arg(&a, 0))?;
            c.args.borrow_mut().extend(more);
        }
        "env" => {
            let (k, x) = (
                text(&arg(&a, 0)).unwrap_or_default(),
                text(&arg(&a, 1)).unwrap_or_default(),
            );
            c.env.borrow_mut().push((k, Some(x)));
        }
        "envs" => {
            for pair in crate::library::iterators::collect_all(i, &arg(&a, 0))? {
                let k = read_field(&pair, "0")
                    .and_then(|k| text(&k))
                    .unwrap_or_default();
                let x = read_field(&pair, "1")
                    .and_then(|x| text(&x))
                    .unwrap_or_default();
                c.env.borrow_mut().push((k, Some(x)));
            }
        }
        "env_remove" => c
            .env
            .borrow_mut()
            .push((text(&arg(&a, 0)).unwrap_or_default(), None)),
        "env_clear" => *c.clear.borrow_mut() = true,
        "current_dir" => {
            let p = path_arg(i, &a, 0);
            *c.cwd.borrow_mut() = Some(p);
        }
        "stdin" => {}
        "stdout" | "stderr" => {
            let mode = text(&arg(&a, 0));
            let slot = if name == "stdout" {
                &c.stdout
            } else {
                &c.stderr
            };
            *slot.borrow_mut() = mode;
        }
        "get_program" => return Ok(Value::str(&c.program)),
        "get_args" => {
            let args: Vec<Value> = c.args.borrow().iter().map(Value::str).collect();
            return Ok(crate::library::iterators::iter_of(i, args));
        }
        "spawn" => {
            let request = request(i, c, None);
            let child = match host(i).system.spawn(&request) {
                Ok(child) => Rc::new(RefCell::new(child)),
                Err(e) => return Ok(err(i, Value::Opaque(Rc::new(IoError::of(&e))))),
            };
            let mut fields = uast_eval::Map::namespace();
            let stdin = Value::Opaque(Rc::new(ChildStdin(child.clone())));
            let stdin = some(i, stdin);
            fields.insert_str("stdin", stdin);
            let none = nothing(i);
            fields.insert_str("stdout", none.clone());
            fields.insert_str("stderr", none);
            fields.insert_str(
                "$child",
                Value::Opaque(Rc::new(ChildValue {
                    command: v.clone(),
                    child,
                })),
            );
            return Ok(ok(i, Value::map(fields)));
        }
        "output" | "status" => {
            let ran = run(i, c, None);
            return Ok(finish(i, c, ran, name == "output"));
        }
        _ => return Err(wrong(i, format!("a Command has no method {name}"))),
    }
    Ok(v)
}

/// How a child that ran ended: `Output` when the program keeps what it
/// printed, else its `ExitStatus`, with what it printed shown as the
/// program's own unless the program sent it elsewhere.
fn finish(
    i: &mut Interpreter,
    c: &CommandValue,
    ran: std::io::Result<crate::library::system::Ran>,
    keep: bool,
) -> Value {
    match ran {
        Ok(ran) => {
            let status = Value::Opaque(Rc::new(ExitStatus(ran.status.unwrap_or(-1))));
            let passes = |mode: &Option<String>| match mode.as_deref() {
                Some("inherit") => true,
                Some(_) => false,
                None => !keep,
            };
            if passes(&c.stdout.borrow()) {
                host(i).out(false, &ran.stdout);
            }
            if passes(&c.stderr.borrow()) {
                host(i).out(true, &ran.stderr);
            }
            let value = if keep {
                Value::Opaque(Rc::new(OutputValue {
                    status,
                    stdout: byte_list(&ran.stdout),
                    stderr: byte_list(&ran.stderr),
                }))
            } else {
                status
            };
            ok(i, value)
        }
        Err(e) => {
            let e = Value::Opaque(Rc::new(IoError::of(&e)));
            err(i, e)
        }
    }
}

/// `child.wait()`, `child.wait_with_output()`, and the rest of `Child`.
pub(crate) fn child_method(i: &mut Interpreter, child: &ChildValue, name: &str) -> Outcome {
    let Some(c) = child.command.opaque::<CommandValue>() else {
        return Err(wrong(i, "a child of no command"));
    };
    match name {
        "wait" | "wait_with_output" => {
            let ran = child.child.borrow_mut().wait(host(i).system.as_mut());
            Ok(finish(i, c, ran, name == "wait_with_output"))
        }
        "kill" => {
            let r = child.child.borrow_mut().kill().map(|()| Value::None);
            Ok(io_result(i, r))
        }
        "id" => Ok(Value::Int(child.child.borrow().id() as i128)),
        _ => Err(wrong(i, format!("a Child has no method {name}"))),
    }
}

fn run(
    i: &mut Interpreter,
    c: &CommandValue,
    stdin: Option<Vec<u8>>,
) -> std::io::Result<crate::library::system::Ran> {
    let request = request(i, c, stdin);
    host(i).system.run(&request)
}

/// What the system is asked to run for command `c`.
fn request(i: &mut Interpreter, c: &CommandValue, stdin: Option<Vec<u8>>) -> Run {
    let h = host(i);
    let mut env = if *c.clear.borrow() {
        vec![]
    } else {
        h.env.clone()
    };
    for (k, x) in c.env.borrow().iter() {
        env.retain(|(e, _)| e != k);
        if let Some(x) = x {
            env.push((k.clone(), x.clone()));
        }
    }
    let cwd = c.cwd.borrow().clone().unwrap_or_else(|| h.cwd.clone());
    // A program named by a relative path with a separator is found from
    // the working directory, as the operating system would.
    let program = if c.program.contains('/') {
        h.resolve(&c.program).to_string_lossy().into_owned()
    } else {
        c.program.clone()
    };
    Run {
        program,
        args: c.args.borrow().clone(),
        env,
        cwd,
        stdin,
    }
}

/// The functions of `std::fs`.
pub(crate) fn fs(name: &str) -> Option<Value> {
    Some(match name {
        "read_to_string" | "read" => {
            let as_text = name == "read_to_string";
            Native::value(name, move |i, a| {
                let p = path_arg(i, &a, 0);
                let r = host(i).system.read(&p).and_then(|bytes| {
                    if as_text {
                        String::from_utf8(bytes).map(string).map_err(|_| {
                            std::io::Error::new(
                                std::io::ErrorKind::InvalidData,
                                "stream did not contain valid UTF-8",
                            )
                        })
                    } else {
                        Ok(byte_list(&bytes))
                    }
                });
                Ok(io_result(i, r))
            })
        }
        "write" => Native::value(name, |i, a| {
            let p = path_arg(i, &a, 0);
            let contents = bytes_of(&arg(&a, 1)).unwrap_or_default();
            let r = host(i)
                .system
                .write(&p, &contents, false)
                .map(|_| Value::None);
            Ok(io_result(i, r))
        }),
        "create_dir" | "create_dir_all" => {
            let all = name == "create_dir_all";
            Native::value(name, move |i, a| {
                let p = path_arg(i, &a, 0);
                let r = host(i).system.create_dir(&p, all).map(|_| Value::None);
                Ok(io_result(i, r))
            })
        }
        "remove_file" => Native::value(name, |i, a| {
            let p = path_arg(i, &a, 0);
            let r = host(i).system.remove_file(&p).map(|_| Value::None);
            Ok(io_result(i, r))
        }),
        "remove_dir" | "remove_dir_all" => {
            let all = name == "remove_dir_all";
            Native::value(name, move |i, a| {
                let p = path_arg(i, &a, 0);
                let r = host(i).system.remove_dir(&p, all).map(|_| Value::None);
                Ok(io_result(i, r))
            })
        }
        "rename" | "copy" => {
            let copy = name == "copy";
            Native::value(name, move |i, a| {
                let (from, to) = (path_arg(i, &a, 0), path_arg(i, &a, 1));
                let r = if copy {
                    host(i)
                        .system
                        .copy(&from, &to)
                        .map(|n| Value::Int(n as i128))
                } else {
                    host(i).system.rename(&from, &to).map(|_| Value::None)
                };
                Ok(io_result(i, r))
            })
        }
        "metadata" | "symlink_metadata" => {
            let follow = name == "metadata";
            Native::value(name, move |i, a| {
                let p = path_arg(i, &a, 0);
                let r = host(i)
                    .system
                    .metadata(&p, follow)
                    .map(|m| Value::Opaque(Rc::new(MetadataValue(m))));
                Ok(io_result(i, r))
            })
        }
        "exists" => Native::value(name, |i, a| {
            let p = path_arg(i, &a, 0);
            let found = host(i).system.metadata(&p, true).is_ok();
            Ok(ok(i, Value::Bool(found)))
        }),
        "read_dir" => Native::value(name, |i, a| {
            let p = path_arg(i, &a, 0);
            let r = host(i).system.read_dir(&p);
            let r = match r {
                Ok(names) => {
                    let mut entries = vec![];
                    for n in names {
                        let e = Value::Opaque(Rc::new(DirEntry(p.join(n))));
                        entries.push(ok(i, e));
                    }
                    Ok(crate::library::iterators::iter_of(i, entries))
                }
                Err(e) => Err(e),
            };
            Ok(io_result(i, r))
        }),
        "canonicalize" | "read_link" => {
            let link = name == "read_link";
            Native::value(name, move |i, a| {
                let p = path_arg(i, &a, 0);
                let r = if link {
                    host(i).system.read_link(&p)
                } else {
                    host(i).system.canonicalize(&p)
                };
                Ok(io_result(i, r.map(path_value)))
            })
        }
        _ => return None,
    })
}

/// `File::create`, `File::open`, `OpenOptions`.
pub(crate) fn file(name: &str) -> Option<Value> {
    Some(match name {
        "create_new" => Native::value(name, |i, a| {
            let p = path_arg(i, &a, 0);
            // Only a path nothing is at is created, as `create_new` asks.
            let r = match host(i).system.metadata(&p, false) {
                Ok(_) => Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "File exists",
                )),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    host(i).system.write(&p, b"", false)
                }
                Err(e) => Err(e),
            }
            .map(|_| {
                Value::Opaque(Rc::new(FileValue {
                    path: p.clone(),
                    unread: RefCell::new(None),
                }))
            });
            Ok(io_result(i, r))
        }),
        "create" => Native::value(name, |i, a| {
            let p = path_arg(i, &a, 0);
            let r = host(i).system.write(&p, b"", false).map(|_| {
                Value::Opaque(Rc::new(FileValue {
                    path: p.clone(),
                    unread: RefCell::new(None),
                }))
            });
            Ok(io_result(i, r))
        }),
        "open" => Native::value(name, |i, a| {
            let p = path_arg(i, &a, 0);
            let r = host(i).system.read(&p).map(|bytes| {
                Value::Opaque(Rc::new(FileValue {
                    path: p.clone(),
                    unread: RefCell::new(Some(bytes)),
                }))
            });
            Ok(io_result(i, r))
        }),
        _ => return None,
    })
}

pub(crate) fn file_method(
    i: &mut Interpreter,
    receiver: &Value,
    name: &str,
    a: Arguments,
) -> Outcome {
    let v = deref(receiver);
    if let Some(input) = v.opaque::<ChildStdin>() {
        return Ok(match name {
            "write_all" | "write" | "write_str" | "write_fmt" => {
                let bytes = bytes_of(&arg(&a, 0)).unwrap_or_default();
                let n = Value::Int(bytes.len() as i128);
                let r = input
                    .0
                    .borrow_mut()
                    .write_stdin(&bytes)
                    .map(|()| if name == "write" { n } else { Value::None });
                io_result(i, r)
            }
            "flush" => ok(i, Value::None),
            "by_ref" => v,
            _ => return Err(wrong(i, format!("a ChildStdin has no method {name}"))),
        });
    }
    if let Some(s) = v.opaque::<StdStream>() {
        let error = s.0;
        return Ok(match name {
            "write_all" | "write" | "write_str" | "write_fmt" => {
                let bytes = bytes_of(&arg(&a, 0)).unwrap_or_default();
                host(i).out(error, &bytes);
                let n = Value::Int(bytes.len() as i128);
                ok(i, if name == "write" { n } else { Value::None })
            }
            "flush" => ok(i, Value::None),
            "lock" | "by_ref" => v,
            _ => return Err(wrong(i, format!("a standard stream has no method {name}"))),
        });
    }
    let Some(f) = v.opaque::<FileValue>() else {
        return Err(wrong(i, "a File method of something else"));
    };
    Ok(match name {
        "write_all" | "write" | "write_str" | "write_fmt" => {
            let bytes = bytes_of(&arg(&a, 0)).unwrap_or_default();
            let path = f.path.clone();
            let r = host(i).system.write(&path, &bytes, true).map(|_| {
                if name == "write" {
                    Value::Int(bytes.len() as i128)
                } else {
                    Value::None
                }
            });
            io_result(i, r)
        }
        "flush" | "sync_all" | "sync_data" => ok(i, Value::None),
        "read_to_string" | "read_to_end" => {
            let bytes = f.unread.borrow_mut().take().unwrap_or_default();
            let n = bytes.len();
            let target = arg(&a, 0);
            if name == "read_to_string" {
                // Bytes that are not UTF-8 are an error, as std reports
                // them, and nothing is read into the string.
                let Ok(more) = String::from_utf8(bytes) else {
                    let e = std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "stream did not contain valid UTF-8",
                    );
                    return Ok(err(i, Value::Opaque(Rc::new(IoError::of(&e)))));
                };
                let current = text(&target).unwrap_or_default();
                write_through_or_push(i, &target, string(current + &more))?;
            } else if let Value::List(l) = deref(&target) {
                l.borrow_mut()
                    .extend(bytes.iter().map(|b| Value::Int(*b as i128)));
            }
            ok(i, Value::Int(n as i128))
        }
        "metadata" => {
            let path = f.path.clone();
            let r = host(i)
                .system
                .metadata(&path, true)
                .map(|m| Value::Opaque(Rc::new(MetadataValue(m))));
            io_result(i, r)
        }
        "by_ref" => v,
        _ => return Err(wrong(i, format!("a File has no method {name}"))),
    })
}

/// Sets a `&mut String` argument: through its reference, or in place.
fn write_through_or_push(
    i: &mut Interpreter,
    target: &Value,
    value: Value,
) -> Result<(), uast_eval::Exception> {
    if target.opaque::<Reference>().is_some() {
        return write_through(i, target, value);
    }
    if let Some(s) = deref(target).opaque::<RustString>() {
        *s.0.borrow_mut() = text(&value).unwrap_or_default();
    }
    Ok(())
}

/// `std::io` functions.
pub(crate) fn io(name: &str) -> Option<Value> {
    Some(match name {
        "stdout" => Value::Opaque(Rc::new(StdStream(false))),
        "stderr" => Value::Opaque(Rc::new(StdStream(true))),
        _ => return None,
    })
    .map(|stream| Native::value(name, move |_, _| Ok(stream.clone())))
}

/// `io::Error::new`, `io::Error::other`.
/// The name of the `io::ErrorKind` `v` is; `Other` for anything else.
fn error_kind(v: &Value) -> String {
    match deref(v).opaque::<crate::library::values::StdVariant>() {
        Some(variant) if variant.family == crate::library::values::StdEnum::ErrorKind => {
            variant.name.clone()
        }
        _ => "Other".into(),
    }
}

pub(crate) fn io_error_function(name: &str) -> Option<Value> {
    Some(match name {
        "new" => Native::value(name, |i, a| {
            let kind = error_kind(&arg(&a, 0));
            let message = crate::library::format::display(i, &arg(&a, 1))?;
            Ok(io_error(&kind, message))
        }),
        "other" => Native::value(name, |i, a| {
            let message = crate::library::format::display(i, &arg(&a, 0))?;
            Ok(io_error("Other", message))
        }),
        "from" => Native::value(name, |_, a| {
            let kind = error_kind(&arg(&a, 0));
            Ok(io_error(&kind, kind.clone()))
        }),
        _ => return None,
    })
}

/// Methods of the values of this module but paths and commands.
pub(crate) fn value_method(
    i: &mut Interpreter,
    v: &Value,
    name: &str,
    a: &Arguments,
) -> Option<Outcome> {
    let _ = a;
    if let Some(e) = v.opaque::<IoError>() {
        return Some(Ok(match name {
            "kind" => Value::Opaque(Rc::new(crate::library::values::StdVariant {
                family: crate::library::values::StdEnum::ErrorKind,
                name: e.kind.clone(),
            })),
            "raw_os_error" => {
                let code = e.code.map(|c| Value::Int(c as i128));
                option(i, code)
            }
            "to_string" | "description" => string(e.message.clone()),
            "into_inner" | "get_ref" => nothing(i),
            _ => return None,
        }));
    }
    if let Some(s) = v.opaque::<ExitStatus>() {
        return Some(Ok(match name {
            "success" => Value::Bool(s.0 == 0),
            "code" => {
                let code = (s.0 >= 0).then_some(Value::Int(s.0 as i128));
                option(i, code)
            }
            _ => return None,
        }));
    }
    if let Some(o) = v.opaque::<OutputValue>() {
        return Some(Ok(match name {
            "status" => o.status.clone(),
            "stdout" => o.stdout.clone(),
            "stderr" => o.stderr.clone(),
            _ => return None,
        }));
    }
    if let Some(m) = v.opaque::<MetadataValue>() {
        let m = &m.0;
        return Some(Ok(match name {
            "is_dir" => Value::Bool(m.is_dir),
            "is_file" => Value::Bool(m.is_file),
            "is_symlink" => Value::Bool(m.is_symlink),
            "len" => Value::Int(m.len as i128),
            "file_type" => v.clone(),
            "modified" => {
                let t = Value::tuple(vec![
                    Value::Int(m.modified.0 as i128),
                    Value::Int(m.modified.1 as i128),
                ]);
                ok(i, t)
            }
            _ => return None,
        }));
    }
    if let Some(e) = v.opaque::<DirEntry>() {
        return Some(Ok(match name {
            "path" => path_value(e.0.clone()),
            "file_name" => string(
                e.0.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ),
            "metadata" | "file_type" => {
                let p = e.0.clone();
                let r = host(i)
                    .system
                    .metadata(&p, name == "metadata")
                    .map(|m| Value::Opaque(Rc::new(MetadataValue(m))));
                io_result(i, r)
            }
            _ => return None,
        }));
    }
    None
}

/// Methods of `Path` and `PathBuf`.
pub(crate) fn path_method(
    i: &mut Interpreter,
    receiver: &Value,
    name: &str,
    a: Arguments,
) -> Outcome {
    let v = deref(receiver);
    let Some(p) = v.opaque::<PathValue>() else {
        return Err(wrong(i, "a path method of something else"));
    };
    let path = p.0.borrow().clone();
    let a0 = arg(&a, 0);
    let text_of = |x: Option<&std::ffi::OsStr>| x.map(|s| Value::str(s.to_string_lossy()));
    Ok(match name {
        "join" => path_value(path.join(text(&a0).unwrap_or_default())),
        "push" => {
            p.0.borrow_mut().push(text(&a0).unwrap_or_default());
            Value::None
        }
        "pop" => Value::Bool(p.0.borrow_mut().pop()),
        "set_file_name" => {
            p.0.borrow_mut()
                .set_file_name(text(&a0).unwrap_or_default());
            Value::None
        }
        "set_extension" => Value::Bool(
            p.0.borrow_mut()
                .set_extension(text(&a0).unwrap_or_default()),
        ),
        "with_extension" => path_value(path.with_extension(text(&a0).unwrap_or_default())),
        "with_file_name" => path_value(path.with_file_name(text(&a0).unwrap_or_default())),
        "parent" => {
            let parent = path.parent().map(path_value);
            option(i, parent)
        }
        "file_name" => {
            let x = text_of(path.file_name());
            option(i, x)
        }
        "file_stem" => {
            let x = text_of(path.file_stem());
            option(i, x)
        }
        "extension" => {
            let x = text_of(path.extension());
            option(i, x)
        }
        "to_str" => {
            let x = path.to_str().map(Value::str);
            option(i, x)
        }
        "to_string_lossy" | "display" | "as_os_str" | "into_os_string" => {
            Value::str(path.to_string_lossy())
        }
        "to_path_buf" | "to_owned" | "clone" | "into" | "into_path_buf" => path_value(path),
        "as_path" | "as_ref" | "borrow" | "deref" => v.clone(),
        "is_absolute" => Value::Bool(path.is_absolute()),
        "is_relative" => Value::Bool(path.is_relative()),
        "has_root" => Value::Bool(path.has_root()),
        "starts_with" => Value::Bool(path.starts_with(text(&a0).unwrap_or_default())),
        "ends_with" => Value::Bool(path.ends_with(text(&a0).unwrap_or_default())),
        "strip_prefix" => match path.strip_prefix(text(&a0).unwrap_or_default()) {
            Ok(rest) => ok(i, path_value(rest)),
            Err(_) => err(i, Value::str("prefix not found")),
        },
        "components" | "iter" => {
            let parts: Vec<Value> = path
                .components()
                .map(|c| match c {
                    Component::RootDir => Value::str("/"),
                    other => Value::str(other.as_os_str().to_string_lossy()),
                })
                .collect();
            crate::library::iterators::iter_of(i, parts)
        }
        "exists" | "is_file" | "is_dir" | "is_symlink" | "try_exists" => {
            let full = host(i).resolve(&path.to_string_lossy());
            let m = host(i).system.metadata(&full, name != "is_symlink").ok();
            let b = match name {
                "is_file" => m.is_some_and(|m| m.is_file),
                "is_dir" => m.is_some_and(|m| m.is_dir),
                "is_symlink" => m.is_some_and(|m| m.is_symlink),
                _ => m.is_some(),
            };
            if name == "try_exists" {
                ok(i, Value::Bool(b))
            } else {
                Value::Bool(b)
            }
        }
        "canonicalize" | "metadata" | "read_dir" | "read_link" | "symlink_metadata" => {
            let f = fs(name).expect("a function of std::fs");
            i.call(&f, Arguments::new(vec![v.clone()]))?
        }
        "len" => Value::Int(path.as_os_str().len() as i128),
        "is_empty" => Value::Bool(path.as_os_str().is_empty()),
        "eq" | "ne" | "cmp" | "partial_cmp" => {
            let other = text(&a0).unwrap_or_default();
            let o = Path::new(&path).cmp(Path::new(&other));
            match name {
                "eq" => Value::Bool(o.is_eq()),
                "ne" => Value::Bool(o.is_ne()),
                _ => crate::library::compare::ordering_value(i, o),
            }
        }
        _ => return Err(wrong(i, format!("a path has no method {name}"))),
    })
}

/// Records on an `Option` or `Result` the default of what it would hold,
/// for an `unwrap_or_default` the program gives no type for.
fn set_default(v: &Value, default: Value) {
    if let Value::Object(o) = v {
        o.fields.borrow_mut().insert_str("$default", default);
    }
}
