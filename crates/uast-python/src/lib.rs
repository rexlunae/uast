//! Python as a uast language.
//!
//! A file is read into a lossless tree ([`parse`]), lowered into the
//! dynamic layer of `uast-semantic` ([`lower`]), and run by `uast-eval`.

mod comprehension;
mod error;
mod expressions;
mod function_frame;
mod intrinsic;
mod ir;
mod library;
mod locals;
mod loop_frame;
mod lowering;
mod mapper;
mod matching;
mod module_info;
mod namespace_names;
mod source_tree;
mod static_lowering;
mod strings;
mod syntax;

pub use error::Error;
pub use library::{
    Captured, CompiledModules, Environment, EvaluatedModule, FileAccesses, FileStatus, InputWanted,
    MappedEnvironment, PathMap, Programs, PythonHost, RealEnvironment, RunInput, RunRequest,
    RunResult, ScriptEnvironment, ScriptRun, SourceDigest, TracedEnvironment, compile,
};
pub use lowering::lower;
pub use module_info::ModuleInfo;
pub use static_lowering::{imported_module_names, lower_static, lower_static_with_entry};
pub use syntax::{LANGUAGE, parse};

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
