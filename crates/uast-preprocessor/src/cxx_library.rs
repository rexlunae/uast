/// Where a C++ unit's standard library headers (`<vector>`, `<string>`,
/// `<memory>` and the rest, [`CxxLibraryHeader`](crate::CxxLibraryHeader))
/// come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CxxLibrary {
    /// Searched for like any other header, in the configured directories,
    /// with uast's model of one read only where no directory holds it (as
    /// [`Config::standard_headers`](crate::Config::standard_headers) says).
    #[default]
    Directories,
    /// Always uast's model, before any directory is searched, so a copy of
    /// the library in the tree (Chromium's libc++) is never read. A library
    /// header with no model yet is refused by name; `__has_include` of one
    /// is false. The C headers' models are read where no directory holds
    /// one, as with `standard_headers`. Its classes are the intents of specification 0006, which
    /// rustgen writes as Rust's own std types.
    Models,
}
