use serde::{Deserialize, Serialize};

/// Linker/symbol linkage of a function, global, or external declaration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Linkage {
    /// Internal to the translation unit (`static` in C/C++).
    #[default]
    Internal,
    /// Externally visible / linkable symbol.
    External,
    /// Weak symbol overridden by any strong definition.
    Weak,
    /// Deduplicated across translation units (C++ inline / templates).
    LinkOnce,
}
