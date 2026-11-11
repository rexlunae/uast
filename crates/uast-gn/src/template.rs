use crate::{parsed_file::ParsedFile, scope::Scope};
use std::rc::Rc;
use uast_core::NodeId;

/// A `template("name") { ... }` definition.
pub(crate) struct Template {
    /// The file it is written in.
    pub file: Rc<ParsedFile>,
    /// Its body, a block of `file`'s tree.
    pub body: NodeId,
    /// The scope it was defined in, which its body sees.
    pub closure: Scope,
}
