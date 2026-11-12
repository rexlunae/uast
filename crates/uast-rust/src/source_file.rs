/// A Rust source file of a crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub path: String,
    pub text: String,
    /// Whether the modules it declares are found in its own directory
    /// (a crate root or a `mod.rs`) rather than in one named after it.
    pub owns_directory: bool,
}
