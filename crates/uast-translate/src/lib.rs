//! Translates source trees into Rust crates through pluggable frontends and
//! build loaders.
//!
//! A translation is driven by two registries: [`FrontendRegistry`] for the
//! language frontends that lower source files into `uast-semantic` programs,
//! and [`BuildLoaderRegistry`] for the build loaders that read a tree's build
//! graph. Both start with the built-in entries this crate ships and accept
//! caller-registered implementations without touching the built-ins.
//!
//! All progress goes through [`uast_core::ProgressSink`]; this crate never
//! writes to a terminal itself.

mod build_loader_registry;
pub mod c_units;
mod copy_entry;
mod disposition;
mod dynamic_crate;
mod emitted_file;
mod file_context;
mod file_coverage;
mod file_role;
mod frontend;
mod frontend_error;
mod frontend_input;
mod frontend_registry;
pub mod frontends;
mod language_id;
mod linked_workspace;
mod lowered_unit;
mod lowering_mode;
mod lowering_policy;
mod migration_note;
mod pipeline;
mod program_linker;
mod translate_error;
mod translate_options;
mod translate_request;
mod translation_outcome;
mod uast_source;
mod unit_ownership;
mod workspace_crate;
mod workspace_plan;

pub use build_loader_registry::BuildLoaderRegistry;
pub use copy_entry::CopyEntry;
pub use disposition::Disposition;
pub use emitted_file::EmittedFile;
pub use file_context::FileContext;
pub use file_coverage::FileCoverage;
pub use file_role::FileRole;
pub use frontend::Frontend;
pub use frontend_error::FrontendError;
pub use frontend_input::FrontendInput;
pub use frontend_registry::FrontendRegistry;
pub use frontends::{
    AssemblyFrontend, CFrontend, CxxFrontend, JavaScriptFrontend, TypeScriptFrontend,
};
pub use language_id::LanguageId;
pub use linked_workspace::LinkedWorkspace;
pub use lowered_unit::LoweredUnit;
pub use lowering_mode::LoweringMode;
pub use lowering_policy::LoweringPolicy;
pub use migration_note::MigrationNote;
pub use pipeline::translate;
pub use program_linker::ProgramLinker;
pub use translate_error::TranslateError;
pub use translate_options::TranslateOptions;
pub use translate_request::TranslateRequest;
pub use translation_outcome::TranslationOutcome;
pub use uast_source::UastSource;
pub use workspace_crate::WorkspaceCrate;
pub use workspace_plan::WorkspacePlan;
