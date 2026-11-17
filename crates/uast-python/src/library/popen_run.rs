use crate::library::prepared::Prepared;
use uast_eval::Value;

/// A `Popen`'s program: still to run, as it was made, or run, with its
/// output and status.
pub(crate) enum Ran {
    Pending(Box<Prepared>),
    Done(Value, Value, i32),
}
