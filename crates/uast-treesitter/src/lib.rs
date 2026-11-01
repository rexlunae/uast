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

mod kind_mapper;
mod rust;
mod spine;
mod typescript;

pub use kind_mapper::{KindMapper, comment, group, literal, name, token_attributes};
pub use rust::{RustKindMapper, language as rust_language, parse_rust};
pub use spine::{as_uast, leaf_text, parse_with, spine_from_cst};
pub use typescript::{
    TypeScriptKindMapper, language as typescript_language, parse_tsx, parse_typescript,
    tsx_language,
};
