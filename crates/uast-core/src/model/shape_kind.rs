//! The shape of a body's geometry.

use serde::{Deserialize, Serialize};

/// The shape a body is seen or collides as: the union of URDF's, SDFormat's
/// and MJCF's geometry types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShapeKind {
    Box,
    Capsule,
    Cone,
    Cylinder,
    Ellipsoid,
    /// A height field: SDFormat's `heightmap`, MJCF's `hfield`.
    Heightfield,
    /// A raster image extruded to a height (SDFormat).
    Image,
    /// A mesh file.
    Mesh,
    /// An infinite plane.
    Plane,
    /// An extruded polyline (SDFormat).
    Polyline,
    /// A signed distance field (MJCF's `sdf`).
    SignedDistance,
    Sphere,
    /// No shape (SDFormat's `empty`).
    Empty,
}

impl ShapeKind {
    /// Every kind.
    pub const ALL: [Self; 13] = [
        Self::Box,
        Self::Capsule,
        Self::Cone,
        Self::Cylinder,
        Self::Ellipsoid,
        Self::Heightfield,
        Self::Image,
        Self::Mesh,
        Self::Plane,
        Self::Polyline,
        Self::SignedDistance,
        Self::Sphere,
        Self::Empty,
    ];

    /// Its name, `cylinder`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Capsule => "capsule",
            Self::Cone => "cone",
            Self::Cylinder => "cylinder",
            Self::Ellipsoid => "ellipsoid",
            Self::Heightfield => "heightfield",
            Self::Image => "image",
            Self::Mesh => "mesh",
            Self::Plane => "plane",
            Self::Polyline => "polyline",
            Self::SignedDistance => "signed_distance",
            Self::Sphere => "sphere",
            Self::Empty => "empty",
        }
    }

    /// The kind a name names.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}
