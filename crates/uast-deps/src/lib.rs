//! A non-executing frontend for depot_tools DEPS files.
//! DEPS is a Python-based ecosystem convention, not a universal dependency standard.
//! Evaluation supports an explicit subset and does not run Python, hooks, or downloads.
mod document;
mod environment;
mod error;
mod evaluator;
mod mapper;
mod recursed_dep;
mod recursion_state;
mod syntax;
mod value;
pub use document::EvaluatedDeps;
pub use environment::DepsEnvironment;
pub use error::DepsError;
pub use recursed_dep::RecursedDep;
pub use recursion_state::RecursionState;
pub use value::DepsValue;

/// Parse valid Python syntax into the lossless UAST spine with Python language identity.
/// This preserves even constructs the declarative evaluator does not support.
/// Use `evaluate_deps` separately to validate the supported declarative subset.
pub fn parse_deps(source: &str) -> Result<uast_core::Tree, DepsError> {
    let cst = syntax::parse(source)?;
    uast_treesitter::spine_from_cst(
        cst.root_node(),
        &uast_core::SourceLanguage::PYTHON,
        &mapper::DepsKindMapper,
        source,
    )
    .map_err(DepsError::new)
}

/// Evaluate declarative assignments, with inherited < builtin < custom variable precedence.
/// Duplicate keys/assignments, and unsupported constructs are errors.
/// This evaluates data only; it does not validate every gclient directive's schema.
pub fn evaluate_deps(
    source: &str,
    environment: &DepsEnvironment,
) -> Result<EvaluatedDeps, DepsError> {
    document::evaluate(source, environment).map_err(Into::into)
}

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
