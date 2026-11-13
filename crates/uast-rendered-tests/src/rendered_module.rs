use uast_eval::Code;

/// A Python module rendered as Rust when this crate was built.
pub struct RenderedModule {
    /// The file it was rendered from.
    pub path: &'static str,
    /// The name it was rendered as: a file is rendered once for each name
    /// it is run or imported under.
    pub name: &'static str,
    /// The SHA-256 of what the file held when it was rendered.
    pub source: [u8; 32],
    /// What gives its code.
    pub code: fn() -> Code,
}
