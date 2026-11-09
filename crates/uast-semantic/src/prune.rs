/// What simplifying does with one statement it prunes.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Prune {
    Keep,
    Drop,
    /// Keeps only the calls its expression makes.
    Evaluate,
}
