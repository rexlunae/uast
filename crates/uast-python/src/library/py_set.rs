use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::Map;

/// A Python set: a map whose keys are the elements.
#[derive(Default)]
pub(crate) struct PySet {
    /// Shared, so that a keys view is its dict's own map (whose values a
    /// set never reads).
    pub elements: Rc<RefCell<Map>>,
    pub frozen: bool,
    /// Whether it is a dict's `keys()`: a view of the dict's own map, so it
    /// follows the dict's changes, that takes any iterable in its set
    /// operators, as Python's keys views do.
    pub view: bool,
}
