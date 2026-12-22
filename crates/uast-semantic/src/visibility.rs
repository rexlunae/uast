use serde::{Deserialize, Serialize};

/// Lexical/module visibility of a function, type, global, or module.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Visibility {
    /// Visible only inside its defining module or type.
    #[default]
    Private,
    /// Visible to sibling/child modules within the same module tree (`pub(super)` / `protected`).
    Module,
    /// Visible throughout the enclosing crate/package/assembly (`pub(crate)` / `internal`).
    Package,
    /// Exported to external callers (`pub` / `public`).
    Public,
}
