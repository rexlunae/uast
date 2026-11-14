use super::Syntax;
use std::collections::BTreeSet;

/// One way an item is written, with its outer attributes, and the platforms
/// (by index) whose translations write it so.
#[derive(Debug, Clone)]
pub struct Variant {
    pub group: Vec<Syntax>,
    pub targets: BTreeSet<usize>,
}
