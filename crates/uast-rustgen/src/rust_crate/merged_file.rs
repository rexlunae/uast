use super::{ItemKey, Syntax, Variant};
use std::collections::{BTreeSet, HashMap};

/// A file of a crate merged from its platforms' translations so far.
#[derive(Debug)]
pub enum MergedFile {
    /// A Rust file: its inner attributes, the same on every platform, then
    /// its items with the ways each is written. The items are kept in an
    /// order every platform's agrees with: `next` links each to the one
    /// after it, from `first`. `tails` are the comments the platforms end
    /// the file with, each different comment once, in the order first seen:
    /// a comment means nothing to the compiler and `cfg` cannot be put on
    /// one, so they all close the file.
    Rust {
        inner: Vec<Syntax>,
        first: Option<ItemKey>,
        next: HashMap<ItemKey, ItemKey>,
        items: HashMap<ItemKey, Vec<Variant>>,
        tails: Vec<Syntax>,
    },
    /// Any other file, as each platform writes it.
    Text(Vec<(String, BTreeSet<usize>)>),
}
