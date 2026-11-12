use super::*;

/// A child's standard input, written to the running child.
pub struct ChildStdin(pub Rc<RefCell<Box<dyn crate::library::system::Child>>>);
