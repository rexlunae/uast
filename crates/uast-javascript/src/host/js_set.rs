use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::Map;

/// A JavaScript `Set`: a host map from each member to `true`.
pub(crate) struct JsSet {
    pub(crate) members: Rc<RefCell<Map>>,
}

impl JsSet {
    pub(crate) fn new() -> Self {
        Self {
            members: Rc::new(RefCell::new(Map::data())),
        }
    }
}
