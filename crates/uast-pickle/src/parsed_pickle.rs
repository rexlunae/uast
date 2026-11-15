use uast_core::Tree;

/// A pickle read from the start of some bytes: its tree, and where it ends
/// (just past its `STOP`), for whatever reads on.
#[derive(Debug, Clone)]
pub struct ParsedPickle {
    pub tree: Tree,
    pub end: usize,
}
