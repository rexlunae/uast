//! The host's own values: what Rust has that the evaluator's values do not
//! say alone.

use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Scope, Value};

/// An owned, growable `String`. A string literal (`&str`) is a plain
/// string value; a `String` can change in place, through every name it
/// is reachable by, as `push_str` on a `&mut String` changes the caller's.
pub struct RustString(pub RefCell<String>);

/// A place a `&mut` reference reaches, which reading through it reads
/// and writing through it changes.
pub enum Reference {
    /// A variable, in the scope that binds it.
    Variable(Rc<Scope>, String),
    /// A field of an object, map or tuple-like value.
    Field(Value, String),
    /// An element of a vector or the value of a map's key.
    Element(Value, Value),
    /// What a `RefCell` or `Cell` holds.
    Inside(Value),
}

/// A `PathBuf` (and `Path`): a path that can change in place.
pub struct PathValue(pub RefCell<std::path::PathBuf>);

/// A panic unwinding: its message.
pub struct Panic(pub String);

/// `std::process::exit`: the status the program ends with.
pub struct Exit(pub i32);

/// An `std::io::Error`: its kind's name, its message, and the operating
/// system's error number when it came from one.
pub struct IoError {
    pub kind: String,
    pub message: String,
    pub code: Option<i32>,
}

impl IoError {
    pub fn of(error: &std::io::Error) -> Self {
        Self {
            kind: format!("{:?}", error.kind()),
            message: error.to_string(),
            code: error.raw_os_error(),
        }
    }
}

/// An error with context added to it (as anyhow's `context` does): the
/// context, then what caused it.
pub struct ContextError {
    pub context: Value,
    pub cause: Value,
}

/// How a program ended: `ExitStatus`.
pub struct ExitStatus(pub i32);

/// A value wrapped in a type the dynamic program sees through: a
/// `RefCell`, `Cell`, `Rc`, `Box`, `Mutex`, which only change how Rust
/// checks access, not what the value is.
pub struct Cell(pub RefCell<Value>);

/// What an `Rc` or `Arc` points to: cloning it shares the value.
pub struct Shared(pub Value);

/// `Default::default()` of a type the program does not name where it asks
/// (`env::var(..).unwrap_or_default()` bound to an unannotated name): made
/// concrete where it meets a place whose type is written, a struct's field.
pub struct UnknownDefault;
