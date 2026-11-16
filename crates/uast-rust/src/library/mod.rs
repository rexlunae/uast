//! Rust's standard library for programs the evaluator runs: the host that
//! answers their names and methods, and [`run`], which runs a program's
//! `main`.

mod c_strings;
pub(crate) mod cfg;
mod collections;
mod compare;
mod format;
mod globals;
mod helpers;
mod iterators;
mod methods;
mod natives;
mod numbers;
mod os;
mod run;
mod rust_host;
mod rust_library;
mod strings;
mod system;
mod types;
mod values;

pub(crate) use cfg::holds as cfg_holds;
pub use run::{Finished, run, run_crates, run_source, run_source_with};
pub use rust_host::{RustHost, default_cfg};
pub use rust_library::{BridgeCrate, RustLibrary, bridged_functions};
pub use system::{Metadata, Ran, RealSystem, Run, System};
