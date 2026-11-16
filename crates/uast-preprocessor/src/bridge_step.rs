use crate::lexer::{Origin, Token};
use std::path::PathBuf;

/// What is left to read of a cxx bridge's header ([`crate::BridgedInclude`]),
/// one step at a time, each once the one before has been read: a header
/// its declarations need, then the marker where they are declared.
#[derive(Debug, Clone)]
pub(crate) enum BridgeStep {
    /// A header to include, as the bridge's header would: `<name>` when
    /// `angled`, searched for in the configured directories only (the
    /// bridge's header was never written, so it has no directory of its
    /// own), and itself read as a bridge when it is another bridge's.
    Header {
        name: String,
        angled: bool,
        /// The Rust file of the bridge that needs it.
        source: PathBuf,
        /// The `#include` that brought the bridge in.
        origin: Origin,
    },
    /// The `#pragma uast_bridge` line's tokens.
    Marker(Vec<Token>),
}
