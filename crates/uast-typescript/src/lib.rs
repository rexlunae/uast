mod type_script_ast;
mod type_script_parser;

pub use type_script_ast::TypeScriptAst;
pub use type_script_parser::TypeScriptParser;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
