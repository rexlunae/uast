use std::rc::Rc;

/// A constraint in normal form: atoms joined by conjunction and
/// disjunction, with each concept-id replaced by the concept's
/// definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Normal {
    /// An atomic constraint: where it was written and its parameter
    /// mapping, spelled. Two atoms are the same one when both are.
    Atom(Rc<str>),
    /// All of them; none is `true`.
    And(Vec<Normal>),
    /// One of them.
    Or(Vec<Normal>),
}
