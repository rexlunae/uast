//! One element a PLY header declares.

use crate::ply_property::PlyProperty;

/// `element vertex 8` and the properties declared after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlyElement {
    pub(crate) name: String,
    pub(crate) count: u64,
    pub(crate) properties: Vec<PlyProperty>,
}
