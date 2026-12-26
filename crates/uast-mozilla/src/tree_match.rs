/// What a bounded look at an export says about the tree it was built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeMatch {
    /// A fragment names this checkout.
    Ours,
    /// A fragment names another checkout.
    Other,
    /// No fragment read named one: the look ran out before it found one.
    Unknown,
}
