//! The entities every STEP header holds.

use serde::{Deserialize, Serialize};

/// One of the three entities ISO 10303-21 requires in a header, in the
/// order it requires them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StepHeaderEntity {
    /// `FILE_DESCRIPTION`: what the file is, and its implementation level.
    FileDescription,
    /// `FILE_NAME`: name, time stamp, authors, organisations and the systems that wrote it.
    FileName,
    /// `FILE_SCHEMA`: the schemas the data section is written in.
    FileSchema,
}

impl StepHeaderEntity {
    /// Every required entity, in order.
    pub const ALL: [Self; 3] = [Self::FileDescription, Self::FileName, Self::FileSchema];

    /// The entity name as the file writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::FileDescription => "FILE_DESCRIPTION",
            Self::FileName => "FILE_NAME",
            Self::FileSchema => "FILE_SCHEMA",
        }
    }

    /// The required entity an entity name names.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|entity| entity.name() == name)
    }
}
