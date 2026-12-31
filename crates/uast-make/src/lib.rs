//! Make as a build language: reads a Make build into a
//! [`uast_build::BuildGraph`].
//!
//! [`MakeLoader`] reads `compile_commands.json` when the project has one
//! and declarative `GNUmakefile`, `makefile` or `Makefile` rules otherwise.
//! Declarative rules are variables, explicit and pattern rules, automatic
//! variables and simple variable functions; a recipe that is an opaque
//! shell command is refused with a diagnosis naming the file, target and
//! recipe. Nothing is run: no `make` and no compiler.

mod assign_op;
mod make_compile_commands;
mod make_expander;
mod make_file;
mod make_graph;
mod make_loader;
mod make_parser;
mod make_recipe;
mod make_rule;
mod make_target;

pub use make_loader::MakeLoader;
