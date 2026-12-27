use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::Map;

/// A JavaScript `Map`: an ordered map whose keys are data, kept by the host
/// so that its methods are distinguishable from a plain object's members.
pub(crate) struct JsMap {
    pub(crate) entries: Rc<RefCell<Map>>,
}

impl JsMap {
    pub(crate) fn new() -> Self {
        Self {
            entries: Rc::new(RefCell::new(Map::data())),
        }
    }
}
