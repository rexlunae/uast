use super::*;

/// A value wrapped in a type the dynamic program sees through: a
/// `RefCell`, `Cell`, `Rc`, `Box`, `Mutex`, which only change how Rust
/// checks access, not what the value is.
pub struct Cell(pub RefCell<Value>);
