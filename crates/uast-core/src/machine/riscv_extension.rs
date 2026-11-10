use serde::{Deserialize, Serialize};
use std::fmt;

/// One extension in a RISC-V ISA string: its name (`m`, `zba`, `zve32x`, `xtheadba`)
/// and the version it is written with, if any (`2p1` is 2.1).
///
/// The name is open data: vendors (`x…`) and new ratifications (`z…`, `s…`) add names
/// faster than any registry, so it is kept as written, lower-cased.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RiscvExtension {
    /// The name, lower-cased.
    pub name: String,
    /// The major and minor version, if the string gives one (a lone major is `.0`).
    pub version: Option<(u32, u32)>,
}

impl RiscvExtension {
    /// An extension written without a version.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: None,
        }
    }

    /// Whether this is a single-letter (standard, unprefixed) extension.
    pub fn is_single_letter(&self) -> bool {
        self.name.len() == 1
    }
}

impl fmt::Display for RiscvExtension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)?;
        if let Some((major, minor)) = self.version {
            write!(f, "{major}p{minor}")?;
        }
        Ok(())
    }
}
