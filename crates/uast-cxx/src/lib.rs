//! C++ read with its meaning, as a compiler's front end reads it.
//!
//! The preprocessor ([`uast_preprocessor::preprocess`]) gives a translation
//! unit's tokens; [`parse`] reads its declarations from them. C++ cannot be
//! parsed without knowing what its names are: whether `a<b>(c)` is a call of
//! a template or two comparisons, whether `T(x);` declares `x` or converts
//! it, depend on what `a` and `T` were declared as. So names are looked up
//! as they are read, in the scopes the declarations so far have made.
//!
//! Bodies, initializers and other expressions are kept as the tokens they
//! span, for whoever needs their values to read them.

pub mod cindex;
mod file_id;
mod function_suffix;
pub mod lookup;
pub mod lower;
mod parse_error;
mod parser;
mod presumed_line;
pub mod sema;
mod source_file;
mod string_literal;
mod suffix;
pub mod syntax;
mod token;
mod token_kind;

pub use parse_error::ParseError;
pub use parser::{Parser, is_keyword};

pub use file_id::FileId;
use function_suffix::FunctionSuffix;
pub use presumed_line::PresumedLine;
pub use source_file::SourceFile;
use suffix::Suffix;
pub use token::{Token, tokens};
pub use token_kind::TokenKind;

use std::{collections::HashMap, path::PathBuf, rc::Rc};
use syntax::Declaration;

/// A translation unit read: its tokens, its declarations, and what could
/// not be read.
pub struct Unit {
    pub tokens: Vec<Token>,
    pub declarations: Vec<Declaration>,
    pub errors: Vec<ParseError>,
    /// The files its tokens were read from, by [`FileId`]: empty for a
    /// unit read from tokens alone.
    pub files: Rc<[SourceFile]>,
    /// The file the unit was preprocessed from, among [`Self::files`]:
    /// `None` for a unit read from tokens alone.
    pub main_file: Option<FileId>,
    /// The tokens a `#line` directive or line marker moved, by index.
    pub presumed_lines: Rc<HashMap<usize, PresumedLine>>,
}

/// The files a preprocessed unit read, by [`FileId`].
fn source_files(preprocessed: &uast_preprocessor::Preprocessed) -> Rc<[SourceFile]> {
    preprocessed
        .files
        .iter()
        .map(|(path, bytes)| SourceFile {
            path: Rc::from(path.display().to_string()),
            bytes: bytes.clone(),
        })
        .collect()
}

/// Reads the declarations of a preprocessed translation unit.
pub fn parse(preprocessed: &uast_preprocessor::Preprocessed) -> Unit {
    let mut unit = parse_tokens(tokens(&preprocessed.tree));
    unit.files = source_files(preprocessed);
    unit.main_file = Some(FileId(preprocessed.main as u32));
    unit.presumed_lines = Rc::new(token::presumed_lines(&preprocessed.tree));
    unit
}

/// Reads the declarations of a preprocessed translation unit whose
/// includes of cxx bridges' headers ([`uast_preprocessor::Preprocessed::bridged`])
/// stand for `bridges`: each Rust file's `#[cxx::bridge]` modules, by its
/// path as the preprocessor found it. The unit is read for no platform, so
/// a bridge's item under a `cfg` condition is an error and is not
/// declared ([`parse_bridged_for`] decides them).
pub fn parse_bridged(
    preprocessed: &uast_preprocessor::Preprocessed,
    bridges: &HashMap<PathBuf, Rc<[uast_semantic::bridge::Bridge]>>,
) -> Unit {
    let mut unit = parse_tokens_with(tokens(&preprocessed.tree), by_text(bridges), None);
    unit.files = source_files(preprocessed);
    unit.main_file = Some(FileId(preprocessed.main as u32));
    unit.presumed_lines = Rc::new(token::presumed_lines(&preprocessed.tree));
    unit
}

/// Reads a unit as [`parse_bridged`] does, for the platform it was
/// preprocessed for: `cfg` says whether a Rust `cfg` condition (as
/// written in `#[cfg(...)]`) holds there, and a bridge's item, field or
/// variant is declared when its condition does.
pub fn parse_bridged_for(
    preprocessed: &uast_preprocessor::Preprocessed,
    bridges: &HashMap<PathBuf, Rc<[uast_semantic::bridge::Bridge]>>,
    cfg: &dyn Fn(&str) -> bool,
) -> Unit {
    let mut unit = parse_tokens_with(tokens(&preprocessed.tree), by_text(bridges), Some(cfg));
    unit.files = source_files(preprocessed);
    unit.main_file = Some(FileId(preprocessed.main as u32));
    unit.presumed_lines = Rc::new(token::presumed_lines(&preprocessed.tree));
    unit
}

/// `bridges` by the text of their paths, as `#pragma uast_bridge` names
/// them.
fn by_text(
    bridges: &HashMap<PathBuf, Rc<[uast_semantic::bridge::Bridge]>>,
) -> HashMap<String, Rc<[uast_semantic::bridge::Bridge]>> {
    bridges
        .iter()
        .map(|(path, b)| (path.display().to_string(), b.clone()))
        .collect()
}

/// Reads the declarations of a unit's tokens.
pub fn parse_tokens(tokens: Vec<Token>) -> Unit {
    parse_tokens_with(tokens, HashMap::new(), None)
}

fn parse_tokens_with(
    mut tokens: Vec<Token>,
    bridges: HashMap<String, Rc<[uast_semantic::bridge::Bridge]>>,
    cfg: Option<&dyn Fn(&str) -> bool>,
) -> Unit {
    let (declarations, errors, synthetic) = {
        let mut p = Parser::new(&tokens);
        p.bridges = bridges;
        p.cfg = cfg;
        let declarations = p.unit();
        (declarations, p.errors, p.synthetic)
    };
    tokens.extend(synthetic);
    Unit {
        tokens,
        declarations,
        errors,
        files: Rc::from(Vec::new()),
        main_file: None,
        presumed_lines: Rc::default(),
    }
}

#[cfg(test)]
mod tests;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
