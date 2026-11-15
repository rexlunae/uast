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
pub mod sema;
mod string_literal;
mod suffix;
pub mod syntax;
mod token;
mod token_kind;

pub use parse_error::ParseError;
pub use parser::{Parser, is_keyword};

pub use file_id::FileId;
use function_suffix::FunctionSuffix;
use suffix::Suffix;
pub use token::{Token, tokens};
pub use token_kind::TokenKind;

use syntax::Declaration;

/// A translation unit read: its tokens, its declarations, and what could
/// not be read.
pub struct Unit {
    pub tokens: Vec<Token>,
    pub declarations: Vec<Declaration>,
    pub errors: Vec<ParseError>,
}

/// Reads the declarations of a preprocessed translation unit.
pub fn parse(preprocessed: &uast_preprocessor::Preprocessed) -> Unit {
    parse_tokens(tokens(&preprocessed.tree))
}

/// Reads the declarations of a unit's tokens.
pub fn parse_tokens(tokens: Vec<Token>) -> Unit {
    let (declarations, errors) = {
        let mut p = Parser::new(&tokens);
        let declarations = p.unit();
        (declarations, p.errors)
    };
    Unit {
        tokens,
        declarations,
        errors,
    }
}

#[cfg(test)]
mod tests;
