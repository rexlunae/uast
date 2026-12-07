//! GN, the build language of Chromium and the projects around it, as a
//! language of its own (language `code:gn`).
//!
//! [`parse`] reads one GN file into a lossless syntax tree. [`evaluate`]
//! then does what `gn gen` does, from the files alone: it runs `.gn`, the
//! build arguments (`args.gn`), `BUILDCONFIG.gn` once for each toolchain the
//! build uses, and every `BUILD.gn` the root one reaches through its
//! targets' dependencies, with imports, `declare_args`, templates,
//! `set_defaults`, conditions and `foreach` as GN defines them, and applies
//! configurations the way GN does. The result is a build-system-neutral
//! [`uast_build::BuildGraph`].
//!
//! Nothing is run: neither `gn` nor `ninja`, nor the scripts the build
//! names. Files are read and `exec_script` answered through a [`Host`].
mod assign_op;
mod binary_op;
mod caller;
mod config_def;
mod error;
mod evaluation;
mod exec;
mod expand;
mod file_system;
mod flags;
mod frame;
mod functions;
mod host;
mod journal;
mod label;
mod lexer;
mod loader;
mod node_kind;
mod output;
mod output_conversion;
mod parsed_file;
mod parser;
mod paths;
mod pattern;
mod platform_scan;
#[cfg(feature = "python")]
mod python_scripts;
mod resolve;
mod scope;
mod scope_data;
mod settings;
mod syntax;
mod target_def;
mod template;
mod token;
mod token_kind;
mod tool_kind;
mod toolchain_def;
mod toolchain_state;
mod unknown;
mod unknown_values;
mod value;
mod walk;

use assign_op::AssignOp;
use binary_op::BinaryOp;
pub use caller::Caller;
pub use error::Error;
pub use evaluation::Evaluation;
pub use file_system::FileSystem;
pub use host::Host;
pub use label::Label;
pub use node_kind::NodeKind;
#[cfg(feature = "python")]
pub use python_scripts::PythonScripts;
pub use settings::Settings;
pub use syntax::{LANGUAGE, kind_of, parse};
pub use uast_build;
pub use unknown::Unknown;
pub use value::{Members, Value};

/// The build graph of the GN build at `settings.root`, evaluated from its
/// files.
pub fn evaluate(settings: Settings, host: &mut dyn Host) -> Result<uast_build::BuildGraph, Error> {
    let mut loader = loader::Loader::new(settings, host);
    loader.run()?;
    loader.graph()
}

/// [`evaluate`], with the platforms the files it read declare, which an
/// evaluation that stops partway gives too: the files read before it
/// stopped may name platforms the build can be evaluated for in turn.
pub fn evaluate_with_platforms(settings: Settings, host: &mut dyn Host) -> Evaluation {
    let mut loader = loader::Loader::new(settings, host);
    match loader.run().and_then(|()| loader.graph()) {
        Ok(graph) => Evaluation::Done(graph),
        Err(error) => Evaluation::Stopped {
            error,
            platforms: loader.platform_names(),
        },
    }
}

#[cfg(test)]
mod tests;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
