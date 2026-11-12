use super::*;

/// A `Formatter` a program's `fmt` writes to.
pub struct Formatter {
    pub buffer: RefCell<String>,
    pub spec: Spec,
}
