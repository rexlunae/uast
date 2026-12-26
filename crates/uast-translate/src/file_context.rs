use std::path::Path;
use uast_build::{BuildGraph, Target};

/// What a frontend may consult about a file before deciding its role.
#[derive(Debug, Clone, Copy)]
pub struct FileContext<'a> {
    /// The root of the source tree.
    pub root: &'a Path,
    /// The build graph, when the tree was read through a build loader.
    pub graph: Option<&'a BuildGraph>,
    /// The target that names the file, when a target does.
    pub target: Option<&'a Target>,
}

impl<'a> FileContext<'a> {
    /// A context for `path`'s root, build graph and target.
    pub fn new(root: &'a Path, graph: Option<&'a BuildGraph>, target: Option<&'a Target>) -> Self {
        Self {
            root,
            graph,
            target,
        }
    }

    /// A context for a tree translated without a build graph.
    pub fn whole_tree(root: &'a Path) -> Self {
        Self {
            root,
            graph: None,
            target: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::FileContext;
    use std::path::Path;

    #[test]
    fn whole_tree_context_has_no_graph_or_target() {
        let context = FileContext::whole_tree(Path::new("/src"));
        assert_eq!(context.root, Path::new("/src"));
        assert!(context.graph.is_none());
        assert!(context.target.is_none());
    }
}
