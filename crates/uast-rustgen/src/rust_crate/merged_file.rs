use super::{ItemKey, Syntax, Variant};
use std::collections::{BTreeSet, HashMap};

/// A file of a crate merged from its platforms' translations so far.
#[derive(Debug)]
pub enum MergedFile {
    /// A Rust file: its inner attributes, the same on every platform, then
    /// each item in the order first seen with the ways it is written.
    Rust {
        inner: Vec<Syntax>,
        order: Vec<ItemKey>,
        items: HashMap<ItemKey, Vec<Variant>>,
    },
    /// Any other file, as each platform writes it.
    Text(Vec<(String, BTreeSet<usize>)>),
}
