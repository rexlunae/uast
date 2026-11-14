use super::Syntax;

/// What makes two top-level items of a crate's platforms the same item, so
/// that where they differ each is kept for its own platforms: the kind and
/// name of a named item, or the whole of one without a name (a `use`, an
/// `impl` by what it implements), and how many alike came before it in its
/// file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ItemKey {
    Named {
        kind: String,
        name: String,
        occurrence: usize,
    },
    Whole {
        item: Vec<Syntax>,
        occurrence: usize,
    },
}
