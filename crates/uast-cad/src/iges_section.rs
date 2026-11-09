//! The five sections of an IGES file.

use serde::{Deserialize, Serialize};

/// A section of a fixed-format IGES file, named by the letter in column 73
/// of each of its lines. The sections come in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum IgesSection {
    /// Free text for a person reading the file.
    Start,
    /// The parameters of the whole file: delimiters, names, units, version.
    Global,
    /// Two lines per entity: its type, form, and where its parameters are.
    Directory,
    /// Each entity's parameters.
    Parameter,
    /// One line with the count of lines in each other section.
    Terminate,
}

impl IgesSection {
    /// Every section, in file order.
    pub const ALL: [Self; 5] = [
        Self::Start,
        Self::Global,
        Self::Directory,
        Self::Parameter,
        Self::Terminate,
    ];

    /// The letter in column 73 that marks a line of this section.
    pub const fn letter(self) -> u8 {
        match self {
            Self::Start => b'S',
            Self::Global => b'G',
            Self::Directory => b'D',
            Self::Parameter => b'P',
            Self::Terminate => b'T',
        }
    }

    /// The section a column-73 letter marks.
    pub fn from_letter(letter: u8) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|section| section.letter() == letter)
    }
}
