/// A loop being lowered.
pub(crate) struct LoopFrame {
    /// The variable a `break` sets, for a loop with an `else` clause, which
    /// runs only when the loop ends without one.
    pub broke: Option<String>,
}
