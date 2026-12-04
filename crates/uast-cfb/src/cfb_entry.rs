use std::path::PathBuf;

/// A storage or stream in a compound file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfbEntry {
    /// Absolute path inside the compound file.
    pub path: PathBuf,
    /// Storage class identifier.
    pub clsid: String,
    /// Application-defined storage state.
    pub state_bits: u32,
    /// Stream contents, or `None` for a storage.
    pub contents: Option<Vec<u8>>,
}
