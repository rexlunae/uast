// The main type lives in a file beside its siblings, so the module name matches
// its parent by design (`archive/archive.rs` beside `archive/acl_entry.rs`).
#[allow(clippy::module_inception)]
mod speaker;
mod spoken;

pub use speaker::Speaker;
pub use spoken::Spoken;
