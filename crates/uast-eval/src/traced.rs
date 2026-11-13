use crate::{Exception, Scope};

/// Noting where an error came up through, as the evaluator does for each
/// expression an error leaves.
pub trait Traced {
    /// Notes byte `at` of the file of the module `scope` is in as where the
    /// error came from, unless a place has been noted since it was raised
    /// or last left a function.
    fn at(self, scope: &Scope, at: u64) -> Self;
}

impl<T> Traced for Result<T, Exception> {
    fn at(mut self, scope: &Scope, at: u64) -> Self {
        if let Err(exception) = &mut self
            && exception.open
        {
            exception.note(scope, at);
        }
        self
    }
}
