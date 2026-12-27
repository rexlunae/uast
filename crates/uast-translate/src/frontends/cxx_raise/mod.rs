//! C++ lowered to the semantic layer, and raised from there to Rust.
mod lowered_program;
mod notes;
mod raised;
mod unkept;

pub(crate) const ENTRY: &str = "c_main";

pub(crate) use lowered_program::{is_cpp_path, read_unit};
pub(crate) use raised::raise;
