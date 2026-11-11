#[allow(unused_imports)]
use super::*;

/// The C translation units of one program, handed to the compiler one at a
/// time.
///
/// The compiler asks for a file each time a pass reaches it and is done with
/// it when `visit` returns, so an implementation can read and parse the file
/// on demand and drop its syntax tree afterwards: peak memory is then one
/// syntax tree plus the program being built, not every tree at once. A
/// slice of [`SourceFile`]s is a set whose files are all held already.
pub trait SourceSet {
    /// How many files the program has.
    fn len(&self) -> usize;

    /// Whether the program has no files.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Call `visit` with file `index`. Files are visited in index order in
    /// each pass, and every pass visits every file, so an implementation
    /// that reads ahead can rely on that order; this includes the extra
    /// pass that reads the lines and columns of a diagnostic. An error loading the file is
    /// returned as [`Error::Input`]; an error from `visit` is returned
    /// unchanged.
    fn visit(
        &mut self,
        index: usize,
        visit: &mut dyn FnMut(&SourceFile<'_>) -> Result<()>,
    ) -> Result<()>;
}

impl SourceSet for [SourceFile<'_>] {
    fn len(&self) -> usize {
        <[SourceFile<'_>]>::len(self)
    }

    fn visit(
        &mut self,
        index: usize,
        visit: &mut dyn FnMut(&SourceFile<'_>) -> Result<()>,
    ) -> Result<()> {
        visit(&self[index])
    }
}
