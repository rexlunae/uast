/// What a `break` or `continue` leaves.
#[derive(Debug, Clone)]
pub(crate) struct Jump {
    /// The loop a `break` leaves.
    pub(crate) exit: String,
    /// The loop a `continue` leaves to run the next iteration; none for a
    /// `switch`, which `continue` passes through.
    pub(crate) next: Option<String>,
    /// How many scopes are open outside it: those inside end when a jump
    /// leaves it.
    pub(crate) depth: usize,
}
