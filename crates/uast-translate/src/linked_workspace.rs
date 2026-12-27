use uast_rustgen::RustCrate;

/// The linked workspace, one Rust crate per planned workspace member.
#[derive(Debug, Clone)]
pub struct LinkedWorkspace {
    /// The emitted crates, in the workspace plan's deterministic order.
    pub crates: Vec<RustCrate>,
}

impl LinkedWorkspace {
    /// The crates of the linked workspace.
    pub fn crates(&self) -> &[RustCrate] {
        &self.crates
    }

    /// The crate named `name`, when it is a workspace member.
    pub fn crate_named(&self, name: &str) -> Option<&RustCrate> {
        self.crates.iter().find(|krate| krate.name == name)
    }
}
