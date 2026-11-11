use crate::CFamilyLanguage;
use std::{path::Path, rc::Rc};
use uast_core::Tree;

/// Where the preprocessor reads files from, and who answers the compiler
/// queries the configuration does not.
pub trait Files {
    /// The bytes of the file at `path`, or `None` when there is no such
    /// file (the next directory is then tried).
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>>;

    /// The value of a compiler query (see [`Config::queries`]), such as the
    /// answer of the compiler being stood in for. By default none is known:
    /// `__is_identifier` is then 1 and every other query 0.
    ///
    /// [`Config::queries`]: crate::Config::queries
    fn query(&mut self, key: &str) -> std::io::Result<Option<i64>> {
        let _ = key;
        Ok(None)
    }

    /// The syntax tree of `path` read as `language` that [`keep_tree`]
    /// was given for an earlier unit, with the bytes it was read from. A
    /// host that preprocesses many units keeps the trees of their shared
    /// headers this way instead of reading them again; the tree is used
    /// only if the bytes are still the file's. By default none is kept.
    ///
    /// [`keep_tree`]: Files::keep_tree
    fn tree(&mut self, path: &Path, language: CFamilyLanguage) -> Option<(Rc<[u8]>, Rc<Tree>)> {
        let _ = (path, language);
        None
    }

    /// The syntax tree of `path` read as `language` from `source`, offered
    /// for [`tree`](Files::tree) to give back for a later unit.
    fn keep_tree(
        &mut self,
        path: &Path,
        language: CFamilyLanguage,
        source: Rc<[u8]>,
        tree: Rc<Tree>,
    ) {
        let _ = (path, language, source, tree);
    }
}
