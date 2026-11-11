use std::cell::RefCell;
use uast_eval::Value;

/// An iterator over elements gathered when it was made.
pub(crate) struct PyIter {
    pub elements: Vec<Value>,
    pub next: RefCell<usize>,
}
