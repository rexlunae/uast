use std::cell::RefCell;
use std::rc::Rc;

/// An [`Environment`](crate::Environment) that keeps what a script prints
/// rather than writing it out, so that a [`ScriptRun`](crate::ScriptRun)
/// can give it back.
pub trait Captured {
    /// What the script wrote to standard output and to standard error.
    fn printed(&self) -> Rc<RefCell<(String, String)>>;
}
