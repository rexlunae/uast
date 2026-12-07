//! A translation unit as libclang's C API shows one, for tools written
//! against `clang.cindex`: cursors over the declarations [`crate::sema`]
//! knows, numbered with libclang's kinds; types with their spellings,
//! sizes and declarations; locations in the files read. A command line
//! is read as clang's driver reads it ([`Invocation`]), for clang 24 on
//! x86-64 Linux.

mod cursor;
mod cursor_id;
mod cursor_kind;
mod cursors;
mod cxx_version;
mod diagnostic;
mod flags;
mod invocation;
mod location;
pub mod profile;
mod standard;
mod translation_unit;
mod type_kind;
mod types;
mod x86_feature;

pub use cursor::Cursor;
pub use cursor_id::CursorId;
pub use cursor_kind::CursorKind;
pub use cxx_version::CxxVersion;
pub use diagnostic::Diagnostic;
pub use flags::Flags;
pub use invocation::Invocation;
pub use location::Location;
pub use standard::Standard;
pub use translation_unit::TranslationUnit;
pub use type_kind::TypeKind;
pub use x86_feature::X86Feature;

#[cfg(test)]
mod tests;
