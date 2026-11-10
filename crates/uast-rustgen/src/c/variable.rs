#[allow(unused_imports)]
use super::*;

/// A name in a function's scope.
#[derive(Debug, Clone)]
pub(crate) struct Variable {
    pub(crate) ty: CType,
    pub(crate) storage: Storage,
}

/// How a variable is held.
#[derive(Debug, Clone)]
pub(crate) enum Storage {
    /// A local binding of this name, declared at this node.
    Value(NodeId),
    /// A local whose address is taken: the binding holding its address.
    Memory(String),
    /// A global of this name (a static local).
    Global(String),
}
