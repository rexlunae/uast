use crate::{parsed_file::ParsedFile, scope_data::ScopeData};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};
use uast_core::NodeId;

/// A `template("name") { ... }` definition.
pub(crate) struct Template {
    /// The file it is written in.
    pub file: Rc<ParsedFile>,
    /// Its body, a block of `file`'s tree.
    pub body: NodeId,
    /// The scope it was defined in, which its body sees. The scope holds the
    /// template, so this does not hold the scope: the loader keeps every
    /// scope a template can be defined in (a file's while it runs, an
    /// import's and `BUILDCONFIG.gn`'s for the whole evaluation).
    pub closure: Weak<RefCell<ScopeData>>,
}
