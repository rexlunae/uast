//! Compiles a UAST into Rust source, or fails with the reason it cannot.
//!
//! The input is a spine tree (spec 0001) whose root body is a code `Module`
//! written in the core code vocabulary of §5.2. The tree is lowered into the
//! checked scalar IR of `uast-semantic`; the program must pass
//! `Program::check` before any Rust is written. A node without an exact
//! translation — a class, an import, a `for` loop, a keyword argument, a
//! hole, an `Error` region, a dialect node, an unknown operator — is an
//! [`Error`], never an approximation.
//!
//! Token text is not stored in a tree (spec 0001 §5.4), so literal values are
//! read from the source text that the tree's spans index. For a tree parsed
//! from UAST notation, that is the notation text itself.

mod emitter;
mod error;
mod inference;
mod literal_text;
mod lowering;
mod runtime;
mod rust_program;
mod signature_hints;

pub use error::Error;
pub use rust_program::RustProgram;

use emitter::Emitter;
use inference::Inference;
use lowering::Lowering;
use signature_hints::SignatureHints;
use uast_core::{Tree, Uast};

/// Compiles a `Uast` whose spans index `source`.
pub fn compile(uast: &Uast, source: &str) -> Result<RustProgram, Error> {
    match uast {
        Uast::Tree(tree) => compile_tree(tree, source),
        other => Err(Error::Input(format!(
            "expected a Tree envelope holding code, found {}",
            envelope_name(other)
        ))),
    }
}

/// Compiles a spine tree whose spans index `source`.
pub fn compile_tree(tree: &Tree, source: &str) -> Result<RustProgram, Error> {
    tree.check().map_err(|e| Error::Malformed(e.to_string()))?;
    if !tree.is_finished() {
        return Err(Error::Malformed(
            "the tree still has holes; only a finished tree can be compiled".into(),
        ));
    }
    let (mut program, hints) = Lowering::new(tree, source).program()?;
    Inference::run(&mut program, &hints)?;
    program.check().map_err(Error::Semantic)?;
    Ok(Emitter::emit(&program))
}

/// Compiles UAST notation (see `uast_chumsky::ChumskyParser`).
pub fn compile_notation(notation: &str) -> Result<RustProgram, Error> {
    let uast = uast_chumsky::ChumskyParser::parse(notation).map_err(Error::Input)?;
    compile(&uast, notation)
}

/// Compiles a serde-JSON `Uast` whose spans index `source`.
pub fn compile_json(json: &str, source: &str) -> Result<RustProgram, Error> {
    let uast: Uast = serde_json::from_str(json)
        .map_err(|e| Error::Input(format!("not a serialized Uast: {e}")))?;
    compile(&uast, source)
}

fn envelope_name(uast: &Uast) -> &'static str {
    match uast {
        Uast::Empty => "Empty",
        Uast::Document(_) => "Document",
        Uast::Archive(_) => "Archive",
        Uast::NaturalLanguage(_) => "NaturalLanguage",
        Uast::Stream(_) => "Stream",
        Uast::Tree(_) => "Tree",
        Uast::Spoken(_) => "Spoken",
    }
}
