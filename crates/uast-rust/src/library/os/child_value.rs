use super::*;

/// A spawned `Child`: the program the system started, and the command it
/// was started from.
pub struct ChildValue {
    pub command: Value,
    pub child: Rc<RefCell<Box<dyn crate::library::system::Child>>>,
}
