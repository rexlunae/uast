use std::cell::RefCell;
use uast_eval::Map;

/// A Python set: a map whose keys are the elements.
#[derive(Default)]
pub(crate) struct PySet {
    pub elements: RefCell<Map>,
    pub frozen: bool,
    /// Whether it is a dict's `keys()`: a view that takes any iterable in
    /// its set operators, as Python's keys views do.
    pub view: bool,
}
