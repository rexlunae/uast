//! `backend.mk`, the make fragment a configured Mozilla build writes for
//! each directory: the sources it compiles, the objects it links, and the
//! flags, defines, include directories and compiler it compiles them with.
mod backend_data;
mod parse;
#[cfg(test)]
mod tests;

pub use backend_data::Backend;
pub use parse::{
    export_path, is_unified, label, name, object_name, origin, parse, read, relative, source_dir,
    source_dir_in, tree_path,
};
