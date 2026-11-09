//! A `.shp` file read into a tree and the geometry model.

use crate::{LocatedIssue, ShapeType, ShpRecord};
use serde::{Deserialize, Serialize};
use uast_core::{Envelope, Ordinate, Tree};

/// A shapefile's main file: its header, its records, and what they break.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shp {
    /// The tree. It follows the bytes rather than the geometry: a polyline's
    /// box, counts, part indexes, points and height and measure arrays are each
    /// a node over their own bytes, because the file writes a position's x and y
    /// in one place and its z and m in others.
    pub tree: Tree,
    /// The shape type the header states.
    pub shape_type: ShapeType,
    /// The header's box over x and y, and z for the `Z` types.
    pub envelope: Envelope,
    /// The header's measure range, for the types that may carry measures.
    pub measure_range: Option<(Ordinate, Ordinate)>,
    /// The records, in file order.
    pub records: Vec<ShpRecord>,
    /// The rules the records' geometries break, including a ring wound against
    /// the shapefile's rule (exteriors clockwise, holes counter-clockwise).
    pub issues: Vec<LocatedIssue>,
}
