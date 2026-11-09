use crate::Signedness;

/// How an expression reads a variable, for working out the type it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadKind {
    /// Through a conversion to `bits` bits of this signedness: only its low bits when
    /// that is narrower, and extended by its own signedness when wider.
    Narrow { bits: u16, signedness: Signedness },
    /// As the base of an address: converted to a pointer, or with an offset added
    /// before that, or as the value of a variable taken to hold an address.
    Address,
    /// Any other way, which needs all of it as it is.
    Whole,
}
