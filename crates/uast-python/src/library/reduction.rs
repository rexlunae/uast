//! Which of the two ways CPython's `object` has of saying how an object
//! is made again a call asks.

/// `__reduce__()`, or `__reduce_ex__(protocol)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reduction {
    /// `__reduce__()`: as protocol 0, taking nothing.
    Reduce,
    /// `__reduce_ex__(protocol)`: as the protocol says.
    ReduceEx,
}

impl Reduction {
    /// The method's name, as CPython's words give it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Reduction::Reduce => "__reduce__",
            Reduction::ReduceEx => "__reduce_ex__",
        }
    }
}
