use crate::Value;
use std::cell::RefCell;
use std::rc::Weak;

/// Runtime representation of a `Hold::Weak` reference.
#[derive(Clone)]
pub(crate) struct WeakRef(pub(crate) Weak<RefCell<Value>>);
