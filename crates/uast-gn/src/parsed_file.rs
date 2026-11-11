use uast_core::Tree;

/// A GN file read into its syntax tree.
pub(crate) struct ParsedFile {
    /// The file, as GN names it (`//base/BUILD.gn`).
    pub name: String,
    pub source: String,
    pub tree: Tree,
}
