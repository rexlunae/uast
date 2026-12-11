/// What a `break` or `continue` leaves.
#[derive(Debug, Clone)]
pub(crate) struct Jump {
    /// The loop a `break` leaves.
    pub(crate) exit: String,
    /// The loop a `continue` leaves to run the next iteration; none for a
    /// `switch`, which `continue` passes through.
    pub(crate) next: Option<String>,
    /// How many scopes are open outside what `break` leaves: those inside
    /// end when `break` leaves it.
    pub(crate) exit_depth: usize,
    /// How many scopes are open outside what `continue` leaves: those inside
    /// end when `continue` jumps to the next iteration.
    pub(crate) next_depth: usize,
}
