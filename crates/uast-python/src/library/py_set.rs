use std::cell::RefCell;
use uast_eval::Map;

/// A Python set: a map whose keys are the elements.
#[derive(Default)]
pub(crate) struct PySet {
    pub elements: RefCell<Map>,
    pub frozen: bool,
}
