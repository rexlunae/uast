mod error;
mod host;
mod intrinsic;
mod javascript_ast;
mod javascript_parser;
mod lower;

pub use error::JavaScriptLowerError;
pub use host::JsHost;
pub use intrinsic::JsIntrinsic;
pub use javascript_ast::JavaScriptAst;
pub use javascript_parser::JavaScriptParser;
pub use lower::{lower, lower_module, lower_source, lower_static};

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
