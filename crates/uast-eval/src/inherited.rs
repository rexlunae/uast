//! How a host value answers its side of an operator.

/// How a host value answers its side of `left op right` through its own
/// type's operator ([`Host::inherited_operator`]): as an operand itself,
/// or as the value an object extends whose class derives from its type and
/// says nothing itself of that side.
///
/// [`Host::inherited_operator`]: crate::Host::inherited_operator
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inherited {
    /// It answers in its turn: on the left, before the right operand's
    /// class is asked, unless that class derives from its type (Python's
    /// numbers, a dict's `|`, a set's operators, comparisons).
    Takes,
    /// It answers, but only once both operands' classes have declined
    /// (Python's concatenation and repetition of sequences).
    Last,
    /// It does not take the other operand.
    Declines,
}
