//! The node vocabulary of the geospatial dialect.

use super::{DialectId, NodeType};
use crate::geo::GeometryKind;
use serde::{Deserialize, Serialize};

/// One node kind of the `geo` dialect: the Simple Features model as a tree.
///
/// Every geospatial format's tree uses these kinds, so a polygon read from
/// GeoJSON, WKT, WKB or a shapefile is the same node with the same children:
/// rings, and positions under them. A geometry's kind is its node type, not an
/// attribute, so `Geometry(GeometryKind::Polygon)` is the `Polygon` node.
///
/// In a data language the kinds **specialize** the core data types (spec 0001
/// §7.1): a GeoJSON feature is an `Object` and a polygon's coordinates an
/// `Array`, so a consumer that knows only JSON still reads the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeoNode {
    /// A set of features: a GeoJSON collection, a shapefile, a KML folder.
    FeatureCollection,
    /// A geometry with attributes and an optional id.
    Feature,
    /// A feature's attribute record, in whatever data nodes the format writes.
    Properties,
    /// One geometry, of one kind.
    Geometry(GeometryKind),
    /// A linear ring: one boundary of a polygon.
    Ring,
    /// One coordinate tuple; its children are its ordinates.
    Position,
    /// A bounding box.
    Envelope,
    /// A coordinate reference system, named or defined.
    Crs,
}

impl GeoNode {
    /// Every kind, in type-id order.
    pub fn all() -> impl Iterator<Item = Self> {
        [Self::FeatureCollection, Self::Feature, Self::Properties]
            .into_iter()
            .chain(GeometryKind::ALL.into_iter().map(Self::Geometry))
            .chain([Self::Ring, Self::Position, Self::Envelope, Self::Crs])
    }

    /// The spec name of this kind, for tooling and for the notation. A geometry
    /// is named by its kind (`Polygon`, `Tin`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::FeatureCollection => "FeatureCollection",
            Self::Feature => "Feature",
            Self::Properties => "Properties",
            Self::Geometry(kind) => kind.name(),
            Self::Ring => "Ring",
            Self::Position => "Position",
            Self::Envelope => "Envelope",
            Self::Crs => "Crs",
        }
    }

    /// The kind a spec name names, the inverse of [`GeoNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::all().find(|kind| kind.name() == name)
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2). A
    /// geometry's type id is `0x10` plus its WKB code, so the two numberings
    /// agree.
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::FeatureCollection => 0x01,
            Self::Feature => 0x02,
            Self::Properties => 0x03,
            Self::Geometry(kind) => 0x10 + kind.wkb_code() as u8,
            Self::Ring => 0x30,
            Self::Position => 0x31,
            Self::Envelope => 0x32,
            Self::Crs => 0x33,
        };

        NodeType::dialect(DialectId::GEO, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::GEO {
            return None;
        }
        Self::all().find(|kind| kind.node_type() == node_type)
    }

    /// The geometry kind, when this node is a geometry.
    pub const fn geometry_kind(self) -> Option<GeometryKind> {
        match self {
            Self::Geometry(kind) => Some(kind),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GeoNode;
    use crate::geo::GeometryKind;
    use crate::{DialectId, NodeType};

    #[test]
    fn kinds_round_trip_through_their_type_ids_and_names() {
        let all: Vec<_> = GeoNode::all().collect();
        assert_eq!(all.len(), 3 + GeometryKind::ALL.len() + 4);
        for kind in all {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::GEO);
            assert_eq!(GeoNode::from_type(node_type), Some(kind), "{kind:?}");
            assert_eq!(GeoNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn a_geometry_type_id_carries_its_wkb_code() {
        let polygon = GeoNode::Geometry(GeometryKind::Polygon).node_type();
        assert_eq!(polygon.type_id, 0x13);
        assert_eq!(
            GeoNode::from_type(polygon).and_then(GeoNode::geometry_kind),
            Some(GeometryKind::Polygon)
        );
        assert_eq!(GeoNode::Ring.geometry_kind(), None);
    }

    #[test]
    fn foreign_and_unassigned_types_are_refused() {
        assert_eq!(GeoNode::from_name("Nonsense"), None);
        // 0x10 + 13 would be the abstract `Curve`, which names nothing.
        assert_eq!(
            GeoNode::from_type(NodeType::dialect(DialectId::GEO, 0x1D)),
            None
        );
        assert_eq!(GeoNode::from_type(NodeType::core(0x01)), None);
    }
}
