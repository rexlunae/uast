mod error;
mod lower;
mod static_program;
mod type_script_ast;
mod type_script_parser;

pub use error::TypeScriptLowerError;
pub use lower::lower_static;
pub use static_program::StaticProgram;
pub use type_script_ast::TypeScriptAst;
pub use type_script_parser::TypeScriptParser;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
