use super::*;

/// A place a `&mut` reference reaches, which reading through it reads
/// and writing through it changes.
pub enum Reference {
    /// A variable, in the scope that binds it.
    Variable(Rc<Scope>, String),
    /// A field of an object, map or tuple-like value.
    Field(Value, String),
    /// An element of a vector or the value of a map's key.
    Element(Value, Value),
    /// What a `RefCell` or `Cell` holds.
    Inside(Value),
}
