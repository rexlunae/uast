use super::Arity;

/// What a math node's production rule resolves to (spec 0001 §5.2).
///
/// The distinction between `Unknown` and `Invalid` matters to a constrained
/// producer: `Unknown` is a node that may yet become legal (a `Script` whose
/// `position` has not been set), while `Invalid` is one that can never be,
/// because its attributes name another kind's rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathRule {
    /// The node's rule, known from its kind and attributes.
    Known(Arity),
    /// No rule yet: the count depends on an attribute the node lacks.
    Unknown,
    /// The attributes name a rule this kind cannot have.
    Invalid,
}
