mod javascript_ast;
mod javascript_parser;

pub use javascript_ast::JavaScriptAst;
pub use javascript_parser::JavaScriptParser;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
