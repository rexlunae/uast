//! The standard library modules written natively, and what they share.

use crate::library::builtins::raise;
use crate::library::exception_class::ExceptionClass;
use crate::library::helpers::fail;
use crate::library::python_host::PythonHost;
use crate::library::{
    Environment, argparse_module, hashlib_module, json_module, os_module, path_module, re_module,
    shutil_module, small_modules, struct_module, subprocess_module, sys_module,
};
use std::io;
use uast_eval::{ErrorKind, Exception, Interpreter, Map, Value};

/// The native module `name`, or `None` when it is not one.
pub(crate) fn native_module(host: &mut PythonHost, name: &str) -> Option<Value> {
    let module = match name {
        "sys" => sys_module::module(host),
        "_native_ffi" => crate::library::ffi_module::module(),
        "os" => os_module::module(host),
        "os.path" | "posixpath" => path_module::module(),
        "re" => re_module::module(&host.exceptions),
        "subprocess" => subprocess_module::module(&host.exceptions),
        "argparse" => argparse_module::module(&host.exceptions),
        "_json" => json_module::module(),
        "_pickle" => crate::library::pickle_module::module(),
        "_struct" => struct_module::module(&host.exceptions),
        "hashlib" => hashlib_module::module(),
        "shutil" => shutil_module::module(),
        "time" => small_modules::time(),
        "_collections" => small_modules::collections(&host.builtins),
        "_operator" => small_modules::operator(),
        "_gc" => small_modules::gc(),
        "platform" => small_modules::platform(),
        "errno" => small_modules::errno(),
        "importlib" => small_modules::importlib(),
        // CPython's own finders, which `sys.meta_path` starts with.
        "_frozen_importlib" => {
            let mut module = Map::namespace();
            module.insert_str("__name__", Value::str("_frozen_importlib"));
            for finder in &host.standard_finders {
                module.insert_str(&finder.name, Value::Class(finder.clone()));
            }
            module
        }
        "_types" => {
            let module_type = crate::library::builtins::plain_class_of(
                host,
                crate::library::plain_class::PlainClass::Module,
            );
            small_modules::types(&host.kinds, module_type)
        }
        "math" => crate::library::math_module::math(),
        "_ast_tree" => crate::library::exec_module::ast(),
        "_zlib" => crate::library::zlib_module::module(),
        "_xmlparse" => crate::library::xml_module::module(),
        "unicodedata" => crate::library::unicodedata_module::module(),
        "_cindex" => crate::library::cindex_module::module(),
        "builtins" => {
            let mut module = host.builtins.clone();
            module.make_namespace();
            module.insert_str("__name__", Value::str("builtins"));
            module
        }
        _ => return None,
    };
    Some(Value::map(module))
}

/// Runs `f` on the host's environment.
pub(crate) fn with_environment<T>(
    i: &mut Interpreter,
    f: impl FnOnce(&mut dyn Environment) -> T,
) -> Result<T, Exception> {
    match i.host_as::<PythonHost>() {
        Some(host) => Ok(f(&mut *host.environment)),
        None => Err(fail(i, ErrorKind::Os, "no environment")),
    }
}

/// `ENOTEMPTY`, which the systems number differently.
#[cfg(target_os = "linux")]
const DIRECTORY_NOT_EMPTY: i32 = 39;
#[cfg(not(target_os = "linux"))]
const DIRECTORY_NOT_EMPTY: i32 = 66;

/// The `OSError` (or the subclass for its kind) for `error` on `path`.
pub(crate) fn os_error(i: &mut Interpreter, error: &io::Error, path: &str) -> Exception {
    let (class, number) = match error.kind() {
        io::ErrorKind::NotFound => (ExceptionClass::FileNotFoundError, 2),
        io::ErrorKind::PermissionDenied => (ExceptionClass::PermissionError, 13),
        io::ErrorKind::AlreadyExists => (ExceptionClass::FileExistsError, 17),
        io::ErrorKind::IsADirectory => (ExceptionClass::IsADirectoryError, 21),
        io::ErrorKind::NotADirectory => (ExceptionClass::NotADirectoryError, 20),
        _ if error.raw_os_error().is_some() => {
            (ExceptionClass::OSError, error.raw_os_error().unwrap_or(5))
        }
        // An error the environment made rather than the system has the
        // system's number for its kind.
        io::ErrorKind::ReadOnlyFilesystem => (ExceptionClass::OSError, 30),
        io::ErrorKind::InvalidInput => (ExceptionClass::OSError, 22),
        io::ErrorKind::DirectoryNotEmpty => (ExceptionClass::OSError, DIRECTORY_NOT_EMPTY),
        _ => (ExceptionClass::OSError, 5),
    };
    raise(
        i,
        class,
        vec![
            Value::Int(number.into()),
            Value::str(strerror(error)),
            Value::str(path),
        ],
    )
}

/// The system's message for `error`, as Python's `strerror` has it: without
/// the number Rust adds (`No such file or directory (os error 2)`).
fn strerror(error: &io::Error) -> String {
    // An error the environment made rather than the system says what the
    // system's would.
    if error.raw_os_error().is_none() {
        match error.kind() {
            io::ErrorKind::NotFound => return "No such file or directory".into(),
            io::ErrorKind::PermissionDenied => return "Permission denied".into(),
            io::ErrorKind::AlreadyExists => return "File exists".into(),
            io::ErrorKind::IsADirectory => return "Is a directory".into(),
            io::ErrorKind::NotADirectory => return "Not a directory".into(),
            io::ErrorKind::ReadOnlyFilesystem => return "Read-only file system".into(),
            io::ErrorKind::InvalidInput => return "Invalid argument".into(),
            io::ErrorKind::DirectoryNotEmpty => return "Directory not empty".into(),
            _ => {}
        }
    }
    let text = error.to_string();
    match (error.raw_os_error(), text.rfind(" (os error ")) {
        (Some(_), Some(at)) if text.ends_with(')') => text[..at].to_string(),
        _ => text,
    }
}

/// A module's map, from its entries.
pub(crate) fn module_of(name: &str, entries: Vec<(&str, Value)>) -> Map {
    let mut m = Map::namespace();
    m.insert_str("__name__", Value::str(name));
    for (k, v) in entries {
        m.insert_str(k, v);
    }
    m
}
