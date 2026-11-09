//! The geometry nodes of X3D.

use serde::{Deserialize, Serialize};

/// An X3D geometry node: what a `Shape` draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum X3dGeometryKind {
    Box,
    Cone,
    Cylinder,
    ElevationGrid,
    Extrusion,
    IndexedFaceSet,
    IndexedLineSet,
    IndexedQuadSet,
    IndexedTriangleFanSet,
    IndexedTriangleSet,
    IndexedTriangleStripSet,
    LineSet,
    PointSet,
    QuadSet,
    Sphere,
    Text,
    TriangleFanSet,
    TriangleSet,
    TriangleStripSet,
}

impl X3dGeometryKind {
    pub const ALL: [Self; 19] = [
        Self::Box,
        Self::Cone,
        Self::Cylinder,
        Self::ElevationGrid,
        Self::Extrusion,
        Self::IndexedFaceSet,
        Self::IndexedLineSet,
        Self::IndexedQuadSet,
        Self::IndexedTriangleFanSet,
        Self::IndexedTriangleSet,
        Self::IndexedTriangleStripSet,
        Self::LineSet,
        Self::PointSet,
        Self::QuadSet,
        Self::Sphere,
        Self::Text,
        Self::TriangleFanSet,
        Self::TriangleSet,
        Self::TriangleStripSet,
    ];

    /// The node's name, `IndexedFaceSet`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Cone => "Cone",
            Self::Cylinder => "Cylinder",
            Self::ElevationGrid => "ElevationGrid",
            Self::Extrusion => "Extrusion",
            Self::IndexedFaceSet => "IndexedFaceSet",
            Self::IndexedLineSet => "IndexedLineSet",
            Self::IndexedQuadSet => "IndexedQuadSet",
            Self::IndexedTriangleFanSet => "IndexedTriangleFanSet",
            Self::IndexedTriangleSet => "IndexedTriangleSet",
            Self::IndexedTriangleStripSet => "IndexedTriangleStripSet",
            Self::LineSet => "LineSet",
            Self::PointSet => "PointSet",
            Self::QuadSet => "QuadSet",
            Self::Sphere => "Sphere",
            Self::Text => "Text",
            Self::TriangleFanSet => "TriangleFanSet",
            Self::TriangleSet => "TriangleSet",
            Self::TriangleStripSet => "TriangleStripSet",
        }
    }

    /// The kind a node name names, the inverse of [`X3dGeometryKind::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The field holding the node's indices into its `Coordinate`, for the
    /// indexed kinds.
    pub const fn index_field(self) -> Option<&'static str> {
        match self {
            Self::IndexedFaceSet | Self::IndexedLineSet => Some("coordIndex"),
            Self::IndexedQuadSet
            | Self::IndexedTriangleFanSet
            | Self::IndexedTriangleSet
            | Self::IndexedTriangleStripSet => Some("index"),
            _ => None,
        }
    }

    /// Whether `-1` may separate the node's index runs: faces, polylines,
    /// strips and fans. A triangle or quad set has none.
    pub const fn separated(self) -> bool {
        matches!(
            self,
            Self::IndexedFaceSet
                | Self::IndexedLineSet
                | Self::IndexedTriangleFanSet
                | Self::IndexedTriangleStripSet
        )
    }
}
