use crate::Value;
use std::cell::RefCell;
use std::collections::VecDeque;

/// Runtime representation of a [`TypeDefinition::Channel`](uast_semantic::TypeDefinition::Channel).
pub(crate) struct ChannelValue {
    pub(crate) queue: RefCell<VecDeque<Value>>,
    pub(crate) capacity: Option<u64>,
}
