//! A place where a `.shx` index and its `.shp` disagree.

use crate::{ShapeType, ShxEntry};
use serde::{Deserialize, Serialize};
use std::fmt;

/// One disagreement between an index and the main file it indexes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IndexMismatch {
    /// The headers name different shape types.
    ShapeType { index: ShapeType, main: ShapeType },
    /// The index has a different number of entries than the file has records.
    Count { index: usize, main: usize },
    /// An entry points somewhere other than its record, or gives another length.
    Entry {
        record: usize,
        index: ShxEntry,
        main: ShxEntry,
    },
}

impl fmt::Display for IndexMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShapeType { index, main } => write!(
                f,
                "the index says {} and the main file says {}",
                index.name(),
                main.name()
            ),
            Self::Count { index, main } => {
                write!(f, "the index has {index} entries for {main} records")
            }
            Self::Entry {
                record,
                index,
                main,
            } => write!(
                f,
                "entry {record} says offset {} length {}, and the record is at {} length {}",
                index.offset, index.content_length, main.offset, main.content_length
            ),
        }
    }
}
