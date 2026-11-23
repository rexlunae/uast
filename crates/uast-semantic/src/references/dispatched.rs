use crate::TypeId;

/// A function that is a method of an interface written out, as its body
/// says: see [`Dispatch`](super::Dispatch).
#[derive(Debug, Clone)]
pub(crate) struct Dispatched {
    /// The interface it is a method of; or the one record its first
    /// argument is always of, whose function it calls.
    pub(crate) of: TypeId,
    /// Whether `of` is an interface.
    pub(crate) method_of_interface: bool,
    /// What the method is called in the interface.
    pub(crate) method: String,
    /// For each record of the interface (or for the one record), the
    /// function the body calls for a value of it.
    pub(crate) cases: Vec<(TypeId, String)>,
}
