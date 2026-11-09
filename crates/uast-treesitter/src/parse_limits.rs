/// Resource limits checked iteratively before the recursive spine builder runs.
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
            max_nodes: 1_000_000,
            max_depth: 256,
        }
    }
}
