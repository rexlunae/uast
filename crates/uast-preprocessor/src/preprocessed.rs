use crate::{lexer::Origin, position};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
};
use uast_core::Tree;

/// A preprocessed translation unit.
#[derive(Debug, Clone)]
pub struct Preprocessed {
    /// The translation unit as a tree of tokens: a `token_sequence` of
    /// `TOKEN` leaves, each with its `syntax_kind`, its `text`, and where it
    /// was written: the `file` (an index into [`Self::files`]) and byte
    /// offset `at`, and the outermost `macro` whose use made it, if any. The
    /// root's `language` is `code:c++` or `code:c`.
    pub tree: Tree,
    /// The token tree's text, as the C or C++ parser reads it: the tokens
    /// separated by a newline where a line of the input began and by a space
    /// where the input had whitespace or where two tokens would otherwise
    /// run together. Each token's place in it maps back with
    /// [`Self::locate`].
    pub text: String,
    /// Each file read, in the order first read: its path and contents.
    pub files: Vec<(PathBuf, Rc<[u8]>)>,
    /// The place in [`Self::files`] of the file the unit was preprocessed
    /// from (after the command line's own text and any file it forces in).
    pub main: usize,
    /// For each token: its offset in `text`, and the file and offset it
    /// came from. In `text` order.
    pub(crate) origins: Vec<(u32, Origin)>,
    /// Each macro definition read, in order, the command line's first
    /// (in file 0, `<command line>`).
    pub macros: Vec<crate::MacroDefined>,
    /// Each `#include` left as written, its file in no searched directory
    /// ([`crate::Config::keep_missing_includes`]), in the order read.
    pub unexpanded: Vec<crate::UnexpandedInclude>,
    /// Each `#include` of a cxx bridge's header read as that bridge
    /// ([`crate::Files::bridge_headers`]), in the order read.
    pub bridged: Vec<crate::BridgedInclude>,
    /// Each constant macro kept as its name ([`crate::Config::keep_constants`]),
    /// in the order first used.
    pub kept: Vec<crate::KeptConstant>,
    /// Each condition decided without a file the input does not hold: its
    /// branch is the one for that file's absence. In the order the
    /// conditions were read; within one `#if`, the names its `defined` and
    /// `__has_include` ask about come first, in the order written, then the
    /// names left undefined after its macros are expanded.
    pub decided_without: Vec<crate::ConditionOnMissing>,
    /// Each `#line` directive and line marker read, in the order read; a
    /// file read twice has its marks twice. Each token after one has its
    /// presumed line as its `line` attribute (and `line_name`, when a mark
    /// named its file), for the reading of the file that made it.
    pub line_marks: Vec<crate::LineMark>,
}

impl Preprocessed {
    /// The file, 1-based line and column a byte of [`Self::text`] came from.
    pub fn locate(&self, offset: usize) -> Option<(&Path, usize, usize)> {
        let index = self
            .origins
            .partition_point(|(at, _)| *at as usize <= offset)
            .checked_sub(1)?;
        let (_, origin) = self.origins[index];
        let (path, bytes) = &self.files[origin.file as usize];
        let (line, column) = position(bytes, origin.offset as usize);
        Some((path, line, column))
    }

    /// The files read, by path.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.files.iter().map(|(p, _)| p.as_path())
    }
}
