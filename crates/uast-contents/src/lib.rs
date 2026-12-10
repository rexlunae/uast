//! Reading the languages inside string literals, docstrings and comments.
//!
//! The tree-sitter bridge finds each run of literal text in a program,
//! decodes its escapes or sets aside its comment markers, and asks a
//! [`ContentReader`](uast_treesitter::ContentReader) to read it. This crate's
//! [`ContentParser`] is that reader: it recognises the language a run is
//! written in and returns its tree, so the UAST goes on below a string the
//! way it goes on below a file. Every reader here is lossless: the leaves of
//! the tree it returns cover the text byte for byte, and the bridge places
//! them over the literal as written, so the host tree still reassembles the
//! source exactly.
//!
//! What is recognised, in order:
//!
//! - a regular expression passed to a regex constructor (`re.compile`,
//!   `Regex::new`, `RegExp`, `regexp.MustCompile`, `Pattern.compile`);
//! - a JSON document (`{…}` or `[…]`);
//! - an XML or HTML fragment (`<…>`);
//! - an SQL statement, checked by a full SQL parse;
//! - prose, in whatever human language it is written, with any `printf` or
//!   `{}` placeholders as embedded parts of its sentences;
//! - for comments and docstrings, prose always.
//!
//! A run that is none of these (an identifier, a path, a mode string) stays as
//! the grammar gave it.

mod content_parser;
mod format_embedder;
mod format_role;
mod parts;
mod prose;
mod regex_reader;
mod regex_role;
mod role;
mod sql_reader;
mod sql_role;
mod tiling;

pub use content_parser::ContentParser;
pub use format_embedder::FormatEmbedder;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
