//! Programs rendered as Rust when this crate is built (see `build.rs`),
//! for the tests that run each one both ways: evaluated from its source,
//! and as the Rust it was rendered to.

mod rendered_module;

pub use rendered_module::RenderedModule;

include!(concat!(env!("OUT_DIR"), "/rendered.rs"));
