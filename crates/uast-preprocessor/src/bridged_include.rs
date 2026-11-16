use std::path::PathBuf;

/// An `#include` of the header a cxx bridge would have generated
/// (`"base/x.rs.h"`), which no build step writes: it stands for the
/// `#[cxx::bridge]` module of the Rust file beside it (`base/x.rs`), whose
/// items the C++ front end declares where the directive was. The headers
/// the bridge needs ([`crate::Files::bridge_headers`]) are read in its
/// place, and a `#pragma uast_bridge "<source>"` line follows them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BridgedInclude {
    /// The file name as written, without its `""` or `<>`.
    pub header: String,
    /// The Rust file holding the bridge, as found by the include search.
    pub source: PathBuf,
    /// Where the directive was: the file (an index into
    /// [`crate::Preprocessed::files`]) and byte offset of its `#`.
    pub file: u32,
    pub offset: u32,
}
