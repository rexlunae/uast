//! The names one X3D scope defines.

use std::collections::{HashMap, HashSet};

use uast_core::NodeId;

/// The names one scope defines: the document's scene, or a prototype's body.
#[derive(Default)]
pub(crate) struct X3dScope {
    /// Each `DEF` name, with the node type and element it defines.
    pub(crate) defs: HashMap<String, (String, NodeId)>,
    /// Names a `ROUTE` may also use: those an `IMPORT` brings in.
    pub(crate) imports: HashSet<String>,
    /// The `ROUTE` ends to check once the scope is read: the element, the
    /// attribute, and the name.
    pub(crate) routes: Vec<(NodeId, &'static str, String)>,
}
