use std::fmt;

/// What went wrong, for an error the evaluator or a host function raises.
/// The host turns each into the exception value its language raises
/// (see [`Host::exception`](crate::Host::exception)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// An operation on a value of the wrong kind.
    Type,
    /// A right kind of value but a wrong one.
    Value,
    /// A name bound nowhere.
    Name,
    /// A function's variable read while it has no value.
    Unbound,
    /// A member a value does not have.
    Attribute,
    /// A map key that is not there.
    Key,
    /// A list, tuple or string index out of range.
    Index,
    ZeroDivision,
    /// An integer past what the evaluator holds.
    Overflow,
    /// A value there is no room to make.
    Memory,
    /// An `Assert` whose condition does not hold.
    Assertion,
    /// A module the host cannot find, or one that failed to load.
    Import,
    /// A file or directory that is not there.
    NotFound,
    /// Any other failure of the operating system.
    Os,
    /// A construct the evaluator does not run (memory loads and stores, goto).
    Unsupported,
    /// The program asked to end, as C's `exit` does: the exception's
    /// value is the status it ends with.
    Exit,
    /// The program has ended where it is, as when another program takes
    /// its place (`exec`) or it leaves without cleaning up (`_exit`): the
    /// exception's value is the status it ends with. No handler takes it
    /// and nothing the program left to run on its way out runs.
    Ended,
    /// Anything else.
    Runtime,
}

impl ErrorKind {
    pub fn name(self) -> &'static str {
        match self {
            ErrorKind::Type => "type error",
            ErrorKind::Value => "value error",
            ErrorKind::Name => "name error",
            ErrorKind::Attribute => "attribute error",
            ErrorKind::Key => "key error",
            ErrorKind::Index => "index error",
            ErrorKind::ZeroDivision => "division by zero",
            ErrorKind::Overflow => "overflow",
            ErrorKind::Memory => "out of memory",
            ErrorKind::Assertion => "assertion failed",
            ErrorKind::Import => "import error",
            ErrorKind::NotFound => "not found",
            ErrorKind::Os => "operating system error",
            ErrorKind::Unsupported => "unsupported",
            ErrorKind::Runtime => "runtime error",
            ErrorKind::Exit => "exit",
            ErrorKind::Ended => "ended",
            ErrorKind::Unbound => "unbound variable",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
