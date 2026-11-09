//! A dBASE table read into a tree.

use crate::{DbfEncoding, DbfField, DbfRecord};
use serde::{Deserialize, Serialize};
use uast_core::Tree;

/// A `.dbf` table: a shapefile's attributes, one record per shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dbf {
    /// The tree. Each value is a leaf over its field's bytes: a `String`, a
    /// `Number`, a `Boolean`, or a `Null` for a blank number, date or logical.
    pub tree: Tree,
    /// The version byte: 0x03 for dBASE III, 0x83 with a memo file.
    pub version: u8,
    /// The date of the last update, as YYYY-MM-DD.
    pub last_update: Option<String>,
    /// The encoding text was decoded with, when one was known.
    pub encoding: Option<DbfEncoding>,
    pub fields: Vec<DbfField>,
    pub records: Vec<DbfRecord>,
}
