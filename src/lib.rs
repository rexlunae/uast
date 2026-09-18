pub use uast_core::{Document, Fragment, Line, Uast};

#[cfg(feature = "javascript")]
pub use uast_javascript::{JavaScriptAst, JavaScriptParser};
#[cfg(feature = "rust")]
pub use uast_rust::{RustAst, RustParser};
#[cfg(feature = "text")]
pub use uast_text::TextParser;
#[cfg(feature = "typescript")]
pub use uast_typescript::{TypeScriptAst, TypeScriptParser};
