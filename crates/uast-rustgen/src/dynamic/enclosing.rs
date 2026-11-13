/// A loop around the statement being rendered, in the Rust function being
/// written.
pub(super) struct Enclosing {
    /// The label the program gave the loop, which a break or continue of
    /// the program names.
    pub(super) label: Option<String>,
    /// The label of the Rust loop written for it.
    pub(super) rust: String,
}
