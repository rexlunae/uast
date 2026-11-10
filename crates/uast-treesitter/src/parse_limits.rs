/// Optional resource limits checked iteratively before the spine builder runs.
/// The default sets none: any number of nodes, nested to any depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseLimits {
    /// Maximum CST nodes, including punctuation. UAST trivia can add more nodes.
    pub max_nodes: usize,
    /// Maximum CST nesting (the root has depth one).
    pub max_depth: usize,
}
impl Default for ParseLimits {
    fn default() -> Self {
        Self {
            max_nodes: usize::MAX,
            max_depth: usize::MAX,
        }
    }
}
