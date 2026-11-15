use crate::Value;

/// What a member read only to be called is.
pub(crate) enum Callee {
    /// A class's function and the value it receives first: what reading
    /// the member would have bound together, kept apart, since the bound
    /// method would be made only to be called and dropped.
    Method { receiver: Value, function: Value },
    /// The member, as reading it gives it.
    Read(Value),
}
