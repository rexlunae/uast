//! A `.shx` index read into a tree.

use crate::{IndexMismatch, ShapeType, Shp, ShxEntry};
use serde::{Deserialize, Serialize};
use uast_core::Tree;

/// A shapefile's index: the main file's header again, then one entry per record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shx {
    /// The tree.
    pub tree: Tree,
    /// The shape type the header states.
    pub shape_type: ShapeType,
    /// The entries, in record order.
    pub entries: Vec<ShxEntry>,
}

impl Shx {
    /// Where this index and the main file it indexes disagree. An index is a
    /// claim about the main file, so the answer is a list of verdicts, empty
    /// when every entry points at its record.
    pub fn check(&self, shp: &Shp) -> Vec<IndexMismatch> {
        let mut mismatches = Vec::new();
        if self.shape_type != shp.shape_type {
            mismatches.push(IndexMismatch::ShapeType {
                index: self.shape_type,
                main: shp.shape_type,
            });
        }
        if self.entries.len() != shp.records.len() {
            mismatches.push(IndexMismatch::Count {
                index: self.entries.len(),
                main: shp.records.len(),
            });
        }
        for (record, (entry, actual)) in self.entries.iter().zip(&shp.records).enumerate() {
            let offset = actual.offset / 2;
            if entry.offset as usize != offset || entry.content_length != actual.content_length {
                mismatches.push(IndexMismatch::Entry {
                    record,
                    index: *entry,
                    main: ShxEntry {
                        offset: offset as u32,
                        content_length: actual.content_length,
                    },
                });
            }
        }
        mismatches
    }
}
