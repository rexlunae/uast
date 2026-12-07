//! Rust as a uast language.
//!
//! A file is read into a lossless tree ([`parse`]), lowered into the
//! dynamic layer of `uast-semantic` ([`lower`]), and run by `uast-eval` with
//! a native standard library ([`RustHost`]).

mod bridges;
mod class_kind;
mod error;
mod held_type;
mod intrinsic;
mod intrinsic_keyword;
mod ir;
mod library;
mod lowering;
mod mapper;
mod primitive;
mod rust_ast;
mod rust_parser;
pub mod rustc;
mod source_file;
mod source_tree;
mod syntax;

pub use bridges::bridges;
pub use error::Error;
pub use library::{
    BridgeCrate, Finished, Metadata, Ran, RealSystem, Run, RustHost, RustLibrary, System,
    bridged_functions, default_cfg, run, run_crates, run_source, run_source_with,
};
pub use lowering::{Dependency, lower_crate, lower_crate_for, lower_crates};
pub use rust_ast::RustAst;
pub use rust_parser::RustParser;
pub use source_file::SourceFile;
pub use syntax::{LANGUAGE, parse};

/// Whether the `cfg` predicate `predicate`, as written in `#[cfg(...)]`
/// (`unix`, `target_os = "linux"`, `all(...)`, `any(...)`, `not(...)`),
/// holds for the settings `cfg` ([`default_cfg`], [`rustc::target_cfg`]).
pub fn cfg_holds(predicate: &str, cfg: &[(String, Option<String>)]) -> bool {
    library::cfg::holds(predicate, cfg)
}

#[doc(hidden)]
pub fn dump(source: &str) -> String {
    let tree = parse(source).expect("parses");
    let t = source_tree::SourceTree {
        tree: &tree,
        source,
    };
    let mut out = String::new();
    fn walk(t: &source_tree::SourceTree, n: uast_core::NodeId, depth: usize, out: &mut String) {
        for c in t.all_children(n) {
            let field = t.field_of(c).map(|f| format!("{f}: ")).unwrap_or_default();
            let text = t.text(c);
            let text = if text.len() > 40 { &text[..40] } else { text };
            out.push_str(&format!(
                "{}{field}{} {:?}\n",
                "  ".repeat(depth),
                t.kind(c),
                text
            ));
            walk(t, c, depth + 1, out);
        }
    }
    let root = tree.body().unwrap_or(tree.root());
    walk(&t, root, 0, &mut out);
    out
}

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
