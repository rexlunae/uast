use crate::Value;

/// What a name is in a scope: see [`Scope::binding`](crate::Scope::binding).
#[derive(Debug, Clone)]
pub enum Binding {
    /// A variable with this value.
    Value(Value),
    /// A variable of the running function that has no value now.
    Unbound,
    /// A variable of an enclosing function that has no value now.
    UnboundFree,
}

impl Binding {
    /// The value, when it has one.
    pub fn value(self) -> Option<Value> {
        match self {
            Binding::Value(v) => Some(v),
            _ => None,
        }
    }
}
