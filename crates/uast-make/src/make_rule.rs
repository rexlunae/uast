/// One rule read from a Makefile.
#[derive(Debug, Clone)]
pub(crate) struct MakeRule {
    /// The targets the rule defines, as written.
    pub targets: Vec<String>,
    /// Its prerequisites, expanded with the variables read so far.
    pub prerequisites: Vec<String>,
    /// Its recipe lines, with the leading tab removed and lines joined,
    /// before variable expansion.
    pub recipes: Vec<String>,
    /// Whether its targets or prerequisites contain a `%` pattern.
    pub is_pattern: bool,
    /// The file the rule was read from, relative to the tree root.
    pub source_file: String,
}
