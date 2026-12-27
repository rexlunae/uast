/// One open `if`/`elseif`/`else` block while reading a `CMakeLists.txt`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CmakeConditional {
    /// Whether the block enclosing this one is active.
    pub parent_active: bool,
    /// Whether the current branch is active.
    pub active: bool,
    /// Whether any branch of this block has been taken.
    pub taken: bool,
}
