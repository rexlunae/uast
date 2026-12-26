//! The meaning of a build, apart from the build system that describes it.
//!
//! Each build language (GN, Make, CMake, autoconf, ...) has its own crate
//! that reads its files into a syntax tree and evaluates that tree. What an
//! evaluation yields is the same for every one of them: a [`BuildGraph`] of
//! [`Target`]s, each with the sources it compiles, the preprocessor
//! definitions and include directories it compiles them with, the targets it
//! depends on, and the [`Action`]s that generate files the build needs before
//! it can compile. Paths are relative to the root of the tree; a path that
//! leaves the tree is absolute.
mod action;
mod build_error;
mod build_file;
mod build_graph;
mod build_loader;
mod build_selection;
mod build_system;
mod discover;
mod platform;
mod platform_builds;
mod platform_gap;
mod platform_graph;
mod platform_names;
mod target;
mod target_kind;
mod toolchain;

pub use action::Action;
pub use build_error::BuildError;
pub use build_file::BuildFile;
pub use build_graph::BuildGraph;
pub use build_loader::BuildLoader;
pub use build_selection::BuildSelection;
pub use build_system::BuildSystem;
pub use discover::{build_systems, discover};
pub use platform::Platform;
pub use platform_builds::PlatformBuilds;
pub use platform_gap::PlatformGap;
pub use platform_graph::PlatformGraph;
pub use platform_names::PlatformNames;
pub use target::Target;
pub use target_kind::TargetKind;
pub use toolchain::Toolchain;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
