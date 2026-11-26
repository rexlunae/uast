//! Tree-sitter syntax trees into the UAST spine.
//!
//! Spec 0001 describes a workspace that grows language by language, with each
//! dialect mapping its own grammar onto the shared spine (§4.2, §13). The
//! per-language crates in this workspace wrap external ASTs (`syn`, `swc`) and
//! keep those shapes; this crate supplies the other half — the bridge from a
//! tree-sitter CST to a spine [`Tree`](uast_core::Tree).
//!
//! A dialect supplies only a [`KindMapper`], which turns a tree-sitter node
//! kind into a spine node type. Traversal, trivia and span bookkeeping are
//! shared, so every tree-sitter dialect agrees on how a spine is shaped and
//! on the lossless-reconstruction invariant (spec 0001 §6 INV-2).
//!
//! [`rust`] and [`typescript`] are the reference dialects: two grammars with
//! different kind vocabularies sharing one walker.

mod javascript;
mod kind_mapper;
mod parse_limits;
mod rust;
mod spine;
pub use parse_limits::ParseLimits;
mod typescript;

pub use javascript::{JavaScriptKindMapper, language as javascript_language, parse_javascript};
pub use kind_mapper::{KindMapper, comment, group, literal, name, token_attributes};
pub use rust::{RustKindMapper, language as rust_language, parse_rust};
pub use spine::{
    as_uast, leaf_text, parse_with, parse_with_limits, spine_from_cst, spine_from_cst_with_limits,
};
pub use typescript::{
    TypeScriptKindMapper, language as typescript_language, parse_tsx, parse_typescript,
    tsx_language,
};

mod c_family_inference;
mod c_family_language;
mod syntax_support;
mod yaml;
pub use c_family_inference::{CFamilyInference, infer_c_family, infer_c_family_with_limits};
pub use c_family_language::CFamilyLanguage;
pub use syntax_support::SyntaxSupport;
pub use yaml::{YamlKindMapper, language as yaml_language, parse_yaml};

mod content;
mod content_reader;
mod content_role;
mod contents;
mod decoded;
mod markers;
pub use content::Content;
pub use content_reader::ContentReader;
pub use content_role::ContentRole;
pub use spine::parse_with_contents;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
