//! Whether a protocol is still in use.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Whether a protocol, or one version of it, is still in use.
///
/// Obsolete protocols are in scope: they are what old captures, archives,
/// emulators and retro networks hold, and a tree that can represent anything
/// has to be able to say what an IPX packet or a Gopher menu was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolStatus {
    /// In use and not superseded.
    Current,
    /// Still deployed, but superseded or deprecated: FTP, TLS 1.0, SMB 1 in places.
    Legacy,
    /// Historic: met in captures and archives rather than on networks.
    Obsolete,
}

impl ProtocolStatus {
    /// The status's name as written in the catalog and the wire form.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Legacy => "legacy",
            Self::Obsolete => "obsolete",
        }
    }
}

impl fmt::Display for ProtocolStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
