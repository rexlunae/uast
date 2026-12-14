use std::{collections::HashMap, path::PathBuf};

/// How a translation unit is preprocessed.
#[derive(Debug, Clone, Default)]
pub struct Config {
    /// Macros defined before the first line, as on a command line: `NAME`
    /// (defined as 1) or `NAME=value`. The target's predefined macros
    /// (`__x86_64__`, `__cplusplus` and so on) go here too.
    pub defines: Vec<String>,
    /// Searched for `#include "..."` only, after the including file's own
    /// directory (`-iquote`).
    pub quote_dirs: Vec<PathBuf>,
    /// Searched for both forms (`-I`).
    pub include_dirs: Vec<PathBuf>,
    /// Searched last (`-isystem`, then the toolchain's own directories).
    pub system_dirs: Vec<PathBuf>,
    /// Whether this is C++: `true` and `false` are then 1 and 0 in `#if`.
    pub cplusplus: bool,
    /// Whether the text is assembly preprocessed as C (`.S`, the compiler's
    /// `-x assembler-with-cpp`): a line beginning with `#` that is no
    /// directive is a comment of the assembly, passed on as written.
    pub assembler: bool,
    /// Values of the compiler queries in `#if`, keyed as written with no
    /// spaces, e.g. `__has_feature(cxx_rtti)` or `__has_builtin(__builtin_expect)`.
    /// A query not listed is asked of [`Files::query`].
    pub queries: HashMap<String, i64>,
    /// Read before the main file for their macros only (`-imacros`).
    pub imacros: Vec<PathBuf>,
    /// Read before the main file as if it began by including them
    /// (`-include`), after [`Config::imacros`].
    pub includes: Vec<PathBuf>,
    /// Leave an `#include` whose file is in no searched directory as
    /// written, listed in [`crate::Preprocessed::unexpanded`], instead of
    /// stopping: the input is read with only the files it holds, and what
    /// such a header would declare stays undeclared in the unit.
    pub keep_missing_includes: bool,
    /// Keep a use of a constant macro as its name rather than its value,
    /// listed in [`crate::Preprocessed::kept`]: an object-like macro whose
    /// replacement, fully expanded, is a literal or a parenthesized
    /// expression of literals (and of such macros), as `O_RDONLY` or
    /// `#define BUFSIZE (4 * 1024)`. Where C needs the value (`#`, `##`,
    /// `#if`, a computed `#include`) it is expanded as usual. A name the
    /// unit also uses as an ordinary identifier, or whose value differs
    /// between uses (`__LINE__` in it, or a redefinition), is not kept.
    /// Not in assembly.
    pub keep_constants: bool,
    /// Read uast's own model of a C or C++ standard header
    /// ([`StandardHeader`](crate::StandardHeader)) for an `#include <...>`
    /// of one that no searched directory holds, after every directory has
    /// been searched (so `#include_next` from the tree's own wrapper of it
    /// reaches the model too). The model declares the standard's types,
    /// macros and functions; no system header is read.
    pub standard_headers: bool,
    /// Where the C++ standard library's headers come from: the configured
    /// directories, or always uast's models ([`CxxLibrary::Models`]).
    pub cxx_library: crate::CxxLibrary,
}
