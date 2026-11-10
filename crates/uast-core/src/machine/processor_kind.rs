use serde::{Deserialize, Serialize};
use std::fmt;

/// What a registered processor names: a level or profile of an instruction set, or a
/// model or generation that implements one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessorKind {
    /// A level of an instruction set that compilers target as a whole (`x86-64-v3`).
    Level,
    /// An architecture profile and version (`armv8.2-a`, `armv9-a`).
    Profile,
    /// One vendor's processor model (`znver4`, `cortex-a76`).
    Model,
    /// A GPU generation, which fixes its machine code (`sm_90`, `gfx1100`).
    Generation,
}

impl ProcessorKind {
    /// The kind's name, as serialized.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Level => "level",
            Self::Profile => "profile",
            Self::Model => "model",
            Self::Generation => "generation",
        }
    }
}

impl fmt::Display for ProcessorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
