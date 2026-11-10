//! One property a PLY element declares.

use crate::ply_scalar::PlyScalar;

/// `property float x`, or `property list uchar int vertex_indices`, whose
/// `count` is the type of the length that precedes each list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlyProperty {
    pub(crate) name: String,
    pub(crate) scalar: PlyScalar,
    pub(crate) count: Option<PlyScalar>,
}
