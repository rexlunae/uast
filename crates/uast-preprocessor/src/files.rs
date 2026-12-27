use crate::CFamilyLanguage;
use std::{
    path::{Path, PathBuf},
    rc::Rc,
};
use uast_core::Tree;

/// Where the preprocessor reads files from, and who answers the compiler
/// queries the configuration does not.
pub trait Files {
    /// The bytes of the file at `path`, or `None` when there is no such
    /// file (the next directory is then tried).
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>>;

    /// The path the host identifies a file by for `#pragma once` and for
    /// reading it again: `path` itself unless the host names files by
    /// another identity, such as a root-relative path for an absolute
    /// include inside the root. By default a path is its own identity.
    fn canonical(&self, path: &Path) -> PathBuf {
        path.to_path_buf()
    }

    /// The value of a compiler query (see [`Config::queries`]), such as the
    /// answer of the compiler being stood in for. By default none is known:
    /// `__is_identifier` is then 1 and every other query 0.
    ///
    /// [`Config::queries`]: crate::Config::queries
    fn query(&mut self, key: &str) -> std::io::Result<Option<i64>> {
        let _ = key;
        Ok(None)
    }

    /// For a Rust file `source` (`base/x.rs`) found where its cxx bridge's
    /// header (`base/x.rs.h`) was included but never written: the headers
    /// its `#[cxx::bridge]` declarations need, in order (cxx's own header,
    /// then the bridge's `include!`s), which are read in the header's
    /// place, one after another, from the configured directories (a name
    /// written `<name>` is searched for as `#include <name>` is). `None`
    /// when the file holds no bridge, and the include is then missing as
    /// any other. By default no file is a bridge.
    fn bridge_headers(
        &mut self,
        source: &Path,
        bytes: &[u8],
    ) -> std::io::Result<Option<Vec<String>>> {
        let _ = (source, bytes);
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
