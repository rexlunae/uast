//! An MBTiles file's SQLite header.

use crate::SqliteTextEncoding;
use serde::{Deserialize, Serialize};
use uast_core::Tree;

/// What the first 100 bytes of an MBTiles file say: it is an SQLite database
/// with a page size and count, a text encoding, and the application id
/// MBTiles 1.3 sets (`0x4d504258`, "MPBX"). The tiles themselves live in the
/// database's tables, which this reader does not open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MbTilesHeader {
    pub tree: Tree,
    /// In bytes; the stored 1 means 65536.
    pub page_size: u32,
    /// Whether the page size is a power of two from 512 to 65536.
    pub page_size_ok: bool,
    /// The database's size in pages, as the header records it.
    pub page_count: u32,
    /// `None` for a code other than 1, 2 or 3.
    pub text_encoding: Option<SqliteTextEncoding>,
    pub application_id: u32,
    /// Whether the application id is the one MBTiles sets. Files written before
    /// version 1.3 leave it 0, so a wrong id is a verdict, not a refusal.
    pub application_id_ok: bool,
}

impl MbTilesHeader {
    /// The application id MBTiles 1.3 sets: "MPBX".
    pub const APPLICATION_ID: u32 = 0x4d50_4258;
}
