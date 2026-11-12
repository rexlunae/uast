use crate::Map;
use std::cell::RefCell;
use std::rc::Rc;

/// A set: a map whose keys are the elements. Frozen, it cannot change, and
/// is then a key by its elements: two frozen sets with the same elements
/// are the same key.
#[derive(Default)]
pub struct Set {
    /// Shared, so that a keys view is its dict's own map (whose values a
    /// set never reads).
    pub elements: Rc<RefCell<Map>>,
    pub frozen: bool,
    /// Whether it is a map's keys: a view of the map's own entries, so it
    /// follows the map's changes, that takes any iterable in its set
    /// operators, as Python's keys views do.
    pub view: bool,
}
