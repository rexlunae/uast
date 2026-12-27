//! The Mozilla (`mach`) build, as far as this workspace reads it.
//!
//! Firefox's build is not GN. `configure` is a Python DSL and every
//! `moz.build` is Python that turns those options into target definitions.
//! What is read is the machine-readable export of a configured build,
//! `mach build-backend`: `mozinfo.json` for the options, every `backend.mk`
//! for how each directory is compiled, the global configured flags in
//! `config/autoconf.mk`, and the `dist_include` install manifest for the
//! headers the build exports.
//!
//! Without an export the `moz.build` files are read statically, for what
//! they declare outright; that is an inventory, never the build the compiler
//! runs, so a loader refuses a tree with no export.

pub mod backend;
mod build_graph;
mod declared;
pub mod dist_include;
mod export_files;
pub mod global_config;
mod moz_build;
mod moz_info;
mod mozilla_loader;
mod read;
mod record;
mod resolve;
mod session;
mod source_kind;
mod tree_match;
mod tree_origin;

pub use backend::Backend;
pub use declared::Declared;
pub use dist_include::ManifestEntry;
pub use export_files::ExportFiles;
pub use global_config::GlobalConfig;
pub use moz_info::MozInfo;
pub use mozilla_loader::MozillaLoader;
pub use read::Read;
pub use read::read;
pub use record::Record;
pub use resolve::{
    canonical_target, display, exports_tree, is_root, is_same_checkout, join, mozinfo_path,
    no_export, other_tree, present, resolve_existing_prefix,
};
pub use session::Session;
pub use tree_match::TreeMatch;
pub use tree_origin::TreeOrigin;

/// Where a configured build's machine-readable export is kept, relative to
/// the source root.
pub const EXPORT_DIR: &str = "out/uast-to-rust";

/// The file the build writes its options to at the top of the object
/// directory it was configured in.
pub const MOZINFO: &str = "mozinfo.json";

/// The declaration of a `moz.build` in `directory`.
pub use declared::declared;
/// The `exported` files of a build directory.
pub use export_files::exported;
