//! C and C++ translation units as the build compiles them.
//!
//! Each source a target compiles is preprocessed with that target's defines
//! and include directories, and with the predefined macros, search
//! directories and answers to `__has_builtin` and the like of the toolchain's
//! own compiler, so the compiler of this tool sees the same tokens the
//! build's compiler does. Errors point at the file and line the tokens were
//! written on.

mod command;
mod host;
mod probe;
mod probe_output;
mod unit_language;
mod units;

#[cfg(test)]
mod tests;

pub use command::invocation;
pub use host::original;
pub use unit_language::UnitLanguage;
pub use units::Units;

use std::path::Path;

/// Whether a C-family path is a translation unit when its build compiles it,
/// rather than a header or fragment read through `#include`.
pub fn is_unit(path: &str) -> bool {
    let Some(extension) = Path::new(path).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(extension, "c" | "C")
        || matches!(
            extension.to_ascii_lowercase().as_str(),
            "cc" | "cpp" | "cxx" | "c++"
        )
}

/// Whether a path is read only through `#include`: a header, or a fragment
/// such as an `.inc` X-macro list.
pub fn is_included(path: &str) -> bool {
    let Some(extension) = Path::new(path).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(extension, "H")
        || matches!(
            extension.to_ascii_lowercase().as_str(),
            "h" | "hh" | "hpp" | "hxx" | "h++" | "inc" | "inl" | "ipp" | "tcc" | "tpp" | "def"
        )
}
