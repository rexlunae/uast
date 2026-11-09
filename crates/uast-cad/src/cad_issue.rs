//! A rule a CAD file breaks without being unreadable.

use serde::{Deserialize, Serialize};

use crate::{IgesSection, StepHeaderEntity};

/// A rule a STEP or IGES file breaks. The file is still read, and the node
/// the issue is about carries a verdict where one applies. Offsets are bytes
/// from the start of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CadIssue {
    /// A STEP instance number that an earlier instance already has. References resolve to the first.
    DuplicateInstance { offset: u64, instance: u64 },
    /// A STEP reference to an instance number the file does not declare.
    DanglingReference { offset: u64, instance: u64 },
    /// A STEP string with an escape that is not one ISO 10303-21 defines.
    InvalidString { offset: u64 },
    /// A STEP header without one of the entities it must hold; the offset is the header's.
    MissingHeaderEntity {
        offset: u64,
        entity: StepHeaderEntity,
    },
    /// A value the format does not allow where it is, such as an IGES field
    /// that is not a number or a header parameter of the wrong type.
    InvalidValue { offset: u64 },
    /// An IGES line shorter than 80 columns.
    ShortLine { offset: u64 },
    /// An IGES line whose column-73 letter is not a section's, or a section after one it must precede.
    SectionOrder { offset: u64 },
    /// An IGES line numbered other than one more than the line before it in its section.
    SequenceGap {
        offset: u64,
        section: IgesSection,
        expected: u64,
        found: u64,
    },
    /// An IGES terminate line whose count for a section is not the number of lines it has.
    CountMismatch {
        offset: u64,
        section: IgesSection,
        declared: u64,
        found: u64,
    },
    /// An IGES directory entry whose parameter data is not where it says, or
    /// is not marked as belonging to it. Carries the entry's first sequence number.
    BadPointer { offset: u64, sequence: u64 },
    /// An IGES file without a section every file must have: the Global or
    /// the Terminate section. The offset is where the section should begin.
    MissingSection { offset: u64, section: IgesSection },
}

impl CadIssue {
    /// Where in the file the issue is, in bytes.
    pub fn offset(&self) -> u64 {
        match self {
            Self::DuplicateInstance { offset, .. }
            | Self::DanglingReference { offset, .. }
            | Self::InvalidString { offset }
            | Self::MissingHeaderEntity { offset, .. }
            | Self::InvalidValue { offset }
            | Self::ShortLine { offset }
            | Self::SectionOrder { offset }
            | Self::SequenceGap { offset, .. }
            | Self::CountMismatch { offset, .. }
            | Self::BadPointer { offset, .. }
            | Self::MissingSection { offset, .. } => *offset,
        }
    }
}
