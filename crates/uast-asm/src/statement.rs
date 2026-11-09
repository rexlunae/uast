use uast_core::NodeId;

/// What one statement became: its nodes in order, whether it opens a section (and the
/// section's name), and whether it closes the open one (MASM `name ENDS`).
pub(crate) struct Statement {
    pub(crate) nodes: Vec<NodeId>,
    pub(crate) section: Option<String>,
    pub(crate) ends_section: bool,
}

impl Statement {
    /// Nodes that neither open nor close a section.
    pub(crate) fn of(nodes: Vec<NodeId>) -> Self {
        Self {
            nodes,
            section: None,
            ends_section: false,
        }
    }
}
