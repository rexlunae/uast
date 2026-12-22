use crate::Value;
use std::cell::RefCell;
use std::rc::Rc;

/// Runtime representation of a `Hold::Shared` / `Hold::Managed` reference.
#[derive(Clone)]
pub(crate) struct SharedRef(pub(crate) Rc<RefCell<Value>>);
