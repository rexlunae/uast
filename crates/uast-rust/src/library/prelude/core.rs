// The parts of Rust's core library this interpreter writes in Rust, run
// by the interpreter itself before a program: `Option`, `Result`,
// `Ordering`, and their methods. The standard library's own sources use
// language items and intrinsics; these say the same in plain Rust.

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Option<T> {
    None,
    Some(T),
}

pub use Option::{None, Some};

impl<T> Option<T> {
    pub fn is_some(&self) -> bool {
        matches!(self, Some(_))
    }
    pub fn is_none(&self) -> bool {
        matches!(self, None)
    }
    pub fn is_some_and(self, f: impl FnOnce(T) -> bool) -> bool {
        match self {
            Some(x) => f(x),
            None => false,
        }
    }
    pub fn is_none_or(self, f: impl FnOnce(T) -> bool) -> bool {
        match self {
            Some(x) => f(x),
            None => true,
        }
    }
    pub fn unwrap(self) -> T {
        match self {
            Some(x) => x,
            None => panic!("called `Option::unwrap()` on a `None` value"),
        }
    }
    pub fn expect(self, message: &str) -> T {
        match self {
            Some(x) => x,
            None => panic!("{}", message),
        }
    }
    pub fn unwrap_or(self, default: T) -> T {
        match self {
            Some(x) => x,
            None => default,
        }
    }
    pub fn unwrap_or_else(self, f: impl FnOnce() -> T) -> T {
        match self {
            Some(x) => x,
            None => f(),
        }
    }
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Option<U> {
        match self {
            Some(x) => Some(f(x)),
            None => None,
        }
    }
    pub fn map_or<U>(self, default: U, f: impl FnOnce(T) -> U) -> U {
        match self {
            Some(x) => f(x),
            None => default,
        }
    }
    pub fn map_or_else<U>(self, default: impl FnOnce() -> U, f: impl FnOnce(T) -> U) -> U {
        match self {
            Some(x) => f(x),
            None => default(),
        }
    }
    pub fn inspect(self, f: impl FnOnce(&T)) -> Option<T> {
        if let Some(x) = &self {
            f(x);
        }
        self
    }
    pub fn ok_or<E>(self, error: E) -> Result<T, E> {
        match self {
            Some(x) => Ok(x),
            None => Err(error),
        }
    }
    pub fn ok_or_else<E>(self, f: impl FnOnce() -> E) -> Result<T, E> {
        match self {
            Some(x) => Ok(x),
            None => Err(f()),
        }
    }
    pub fn and<U>(self, other: Option<U>) -> Option<U> {
        match self {
            Some(_) => other,
            None => None,
        }
    }
    pub fn and_then<U>(self, f: impl FnOnce(T) -> Option<U>) -> Option<U> {
        match self {
            Some(x) => f(x),
            None => None,
        }
    }
    pub fn filter(self, predicate: impl FnOnce(&T) -> bool) -> Option<T> {
        if let Some(x) = self {
            if predicate(&x) {
                return Some(x);
            }
        }
        None
    }
    pub fn or(self, other: Option<T>) -> Option<T> {
        match self {
            Some(x) => Some(x),
            None => other,
        }
    }
    pub fn or_else(self, f: impl FnOnce() -> Option<T>) -> Option<T> {
        match self {
            Some(x) => Some(x),
            None => f(),
        }
    }
    pub fn xor(self, other: Option<T>) -> Option<T> {
        match (self, other) {
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            _ => None,
        }
    }
    pub fn zip<U>(self, other: Option<U>) -> Option<(T, U)> {
        match (self, other) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => None,
        }
    }
    pub fn as_ref(&self) -> Option<&T> {
        self
    }
    pub fn as_mut(&mut self) -> Option<&mut T> {
        match self {
            Some(_) => Some(__rt_ref_field(self, "0")),
            None => None,
        }
    }
    pub fn as_deref(&self) -> Option<&T> {
        self
    }
    pub fn as_deref_mut(&mut self) -> Option<&mut T> {
        self.as_mut()
    }
    pub fn cloned(self) -> Option<T> {
        match self {
            Some(x) => Some(x.clone()),
            None => None,
        }
    }
    pub fn copied(self) -> Option<T> {
        self
    }
    pub fn iter(&self) -> Iter<T> {
        __rt_option_iter(self)
    }
    pub fn iter_mut(&mut self) -> Iter<T> {
        __rt_option_iter(self.as_mut())
    }
    pub fn into_iter(self) -> Iter<T> {
        __rt_option_iter(self)
    }
    pub fn flatten(self) -> Option<T> {
        match self {
            Some(inner) => inner,
            None => None,
        }
    }
    pub fn unwrap_unchecked(self) -> T {
        self.unwrap()
    }
    pub fn transpose(self) -> Result<Option<T>, E> {
        match self {
            Some(Ok(x)) => Ok(Some(x)),
            Some(Err(e)) => Err(e),
            None => Ok(None),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Result<T, E> {
    Ok(T),
    Err(E),
}

pub use Result::{Err, Ok};

impl<T, E> Result<T, E> {
    pub fn is_ok(&self) -> bool {
        matches!(self, Ok(_))
    }
    pub fn is_err(&self) -> bool {
        matches!(self, Err(_))
    }
    pub fn is_ok_and(self, f: impl FnOnce(T) -> bool) -> bool {
        match self {
            Ok(x) => f(x),
            Err(_) => false,
        }
    }
    pub fn is_err_and(self, f: impl FnOnce(E) -> bool) -> bool {
        match self {
            Ok(_) => false,
            Err(e) => f(e),
        }
    }
    pub fn ok(self) -> Option<T> {
        match self {
            Ok(x) => Some(x),
            Err(_) => None,
        }
    }
    pub fn err(self) -> Option<E> {
        match self {
            Ok(_) => None,
            Err(e) => Some(e),
        }
    }
    pub fn unwrap(self) -> T {
        match self {
            Ok(x) => x,
            Err(e) => panic!("called `Result::unwrap()` on an `Err` value: {:?}", e),
        }
    }
    pub fn expect(self, message: &str) -> T {
        match self {
            Ok(x) => x,
            Err(e) => panic!("{}: {:?}", message, e),
        }
    }
    pub fn unwrap_err(self) -> E {
        match self {
            Ok(x) => panic!("called `Result::unwrap_err()` on an `Ok` value: {:?}", x),
            Err(e) => e,
        }
    }
    pub fn expect_err(self, message: &str) -> E {
        match self {
            Ok(x) => panic!("{}: {:?}", message, x),
            Err(e) => e,
        }
    }
    pub fn unwrap_or(self, default: T) -> T {
        match self {
            Ok(x) => x,
            Err(_) => default,
        }
    }
    pub fn unwrap_or_else(self, f: impl FnOnce(E) -> T) -> T {
        match self {
            Ok(x) => x,
            Err(e) => f(e),
        }
    }
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Result<U, E> {
        match self {
            Ok(x) => Ok(f(x)),
            Err(e) => Err(e),
        }
    }
    pub fn map_err<F>(self, f: impl FnOnce(E) -> F) -> Result<T, F> {
        match self {
            Ok(x) => Ok(x),
            Err(e) => Err(f(e)),
        }
    }
    pub fn map_or<U>(self, default: U, f: impl FnOnce(T) -> U) -> U {
        match self {
            Ok(x) => f(x),
            Err(_) => default,
        }
    }
    pub fn map_or_else<U>(self, default: impl FnOnce(E) -> U, f: impl FnOnce(T) -> U) -> U {
        match self {
            Ok(x) => f(x),
            Err(e) => default(e),
        }
    }
    pub fn inspect(self, f: impl FnOnce(&T)) -> Result<T, E> {
        if let Ok(x) = &self {
            f(x);
        }
        self
    }
    pub fn inspect_err(self, f: impl FnOnce(&E)) -> Result<T, E> {
        if let Err(e) = &self {
            f(e);
        }
        self
    }
    pub fn and<U>(self, other: Result<U, E>) -> Result<U, E> {
        match self {
            Ok(_) => other,
            Err(e) => Err(e),
        }
    }
    pub fn and_then<U>(self, f: impl FnOnce(T) -> Result<U, E>) -> Result<U, E> {
        match self {
            Ok(x) => f(x),
            Err(e) => Err(e),
        }
    }
    pub fn or<F>(self, other: Result<T, F>) -> Result<T, F> {
        match self {
            Ok(x) => Ok(x),
            Err(_) => other,
        }
    }
    pub fn or_else<F>(self, f: impl FnOnce(E) -> Result<T, F>) -> Result<T, F> {
        match self {
            Ok(x) => Ok(x),
            Err(e) => f(e),
        }
    }
    pub fn as_ref(&self) -> Result<&T, &E> {
        self
    }
    pub fn as_mut(&mut self) -> Result<&mut T, &mut E> {
        match self {
            Ok(_) => Ok(__rt_ref_field(self, "0")),
            Err(_) => Err(__rt_ref_field(self, "0")),
        }
    }
    pub fn as_deref(&self) -> Result<&T, &E> {
        self
    }
    pub fn cloned(self) -> Result<T, E> {
        self.map(|x| x.clone())
    }
    pub fn copied(self) -> Result<T, E> {
        self
    }
    pub fn iter(&self) -> Iter<T> {
        self.as_ref().ok().into_iter()
    }
    pub fn into_iter(self) -> Iter<T> {
        self.ok().into_iter()
    }
    pub fn transpose(self) -> Option<Result<T, E>> {
        match self {
            Ok(Some(x)) => Some(Ok(x)),
            Ok(None) => None,
            Err(e) => Some(Err(e)),
        }
    }
    pub fn context<C>(self, context: C) -> Result<T, Error> {
        match self {
            Ok(x) => Ok(x),
            Err(e) => Err(__rt_context_error(e, context)),
        }
    }
    pub fn with_context<C>(self, f: impl FnOnce() -> C) -> Result<T, Error> {
        match self {
            Ok(x) => Ok(x),
            Err(e) => Err(__rt_context_error(e, f())),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Ordering {
    Less = -1,
    Equal = 0,
    Greater = 1,
}

impl Ordering {
    pub fn is_eq(self) -> bool {
        self == Ordering::Equal
    }
    pub fn is_ne(self) -> bool {
        self != Ordering::Equal
    }
    pub fn is_lt(self) -> bool {
        self == Ordering::Less
    }
    pub fn is_gt(self) -> bool {
        self == Ordering::Greater
    }
    pub fn is_le(self) -> bool {
        self != Ordering::Greater
    }
    pub fn is_ge(self) -> bool {
        self != Ordering::Less
    }
    pub fn reverse(self) -> Ordering {
        match self {
            Ordering::Less => Ordering::Greater,
            Ordering::Equal => Ordering::Equal,
            Ordering::Greater => Ordering::Less,
        }
    }
    pub fn then(self, other: Ordering) -> Ordering {
        match self {
            Ordering::Equal => other,
            _ => self,
        }
    }
    pub fn then_with(self, f: impl FnOnce() -> Ordering) -> Ordering {
        match self {
            Ordering::Equal => f(),
            _ => self,
        }
    }
}

// `std::env::VarError`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum VarError {
    NotPresent,
    NotUnicode(String),
}

impl std::fmt::Display for VarError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            VarError::NotPresent => f.write_str("environment variable not found"),
            VarError::NotUnicode(s) => write!(f, "environment variable was not valid unicode: {:?}", s),
        }
    }
}

// `std::time::Duration`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Duration {
    secs: u64,
    nanos: u32,
}

impl Duration {
    pub const ZERO: Duration = Duration { secs: 0, nanos: 0 };
    pub fn new(secs: u64, nanos: u32) -> Duration {
        Duration { secs: secs + (nanos / 1_000_000_000) as u64, nanos: nanos % 1_000_000_000 }
    }
    pub fn from_secs(secs: u64) -> Duration {
        Duration { secs, nanos: 0 }
    }
    pub fn from_millis(millis: u64) -> Duration {
        Duration::new(millis / 1000, ((millis % 1000) * 1_000_000) as u32)
    }
    pub fn from_micros(micros: u64) -> Duration {
        Duration::new(micros / 1_000_000, ((micros % 1_000_000) * 1000) as u32)
    }
    pub fn from_nanos(nanos: u64) -> Duration {
        Duration::new(nanos / 1_000_000_000, (nanos % 1_000_000_000) as u32)
    }
    pub fn as_secs(&self) -> u64 {
        self.secs
    }
    pub fn subsec_nanos(&self) -> u32 {
        self.nanos
    }
    pub fn subsec_millis(&self) -> u32 {
        self.nanos / 1_000_000
    }
    pub fn as_millis(&self) -> u128 {
        self.secs as u128 * 1000 + (self.nanos / 1_000_000) as u128
    }
    pub fn as_micros(&self) -> u128 {
        self.secs as u128 * 1_000_000 + (self.nanos / 1000) as u128
    }
    pub fn as_nanos(&self) -> u128 {
        self.secs as u128 * 1_000_000_000 + self.nanos as u128
    }
    pub fn as_secs_f64(&self) -> f64 {
        self.secs as f64 + self.nanos as f64 / 1e9
    }
}

// `std::sync::Once`: runs its closure the first time only. The evaluator
// runs one thread, so no other caller waits on it.
pub struct Once {
    done: std::cell::Cell<bool>,
}

impl Once {
    pub const fn new() -> Once {
        Once { done: std::cell::Cell::new(false) }
    }
    pub fn call_once<F: FnOnce()>(&self, f: F) {
        if !self.done.get() {
            self.done.set(true);
            f();
        }
    }
    pub fn is_completed(&self) -> bool {
        self.done.get()
    }
}

// `std::panic::Location`: where a panic happened. (A field and a method
// may not share a name here.)
pub struct Location {
    at_file: String,
    at_line: u32,
    at_column: u32,
}

impl Location {
    pub fn file(&self) -> &str {
        &self.at_file
    }
    pub fn file_as_c_str(&self) -> &std::ffi::CStr {
        std::ffi::CString::new(self.at_file.clone()).unwrap()
    }
    pub fn line(&self) -> u32 {
        self.at_line
    }
    pub fn column(&self) -> u32 {
        self.at_column
    }
    // Where the evaluator says code is written.
    pub fn __at(file: &str, line: u32, column: u32) -> Location {
        Location { at_file: file.to_string(), at_line: line, at_column: column }
    }
}

impl std::fmt::Display for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}:{}:{}", self.at_file, self.at_line, self.at_column)
    }
}

// `std::panic::PanicHookInfo`: what a panic hook is given.
pub struct PanicHookInfo {
    message: String,
    place: Location,
}

impl PanicHookInfo {
    pub fn location(&self) -> Option<&Location> {
        Some(&self.place)
    }
    pub fn payload_as_str(&self) -> Option<&str> {
        Some(&self.message)
    }
}

impl std::fmt::Display for PanicHookInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "panicked at {}:\n{}", self.place, self.message)
    }
}

// The information a panic hook is given, as the evaluator makes it.
pub fn __panic_hook_info(message: String, file: String, line: u32, column: u32) -> PanicHookInfo {
    PanicHookInfo {
        message,
        place: Location { at_file: file, at_line: line, at_column: column },
    }
}
