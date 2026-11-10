//! A TopoJSON topology.

use crate::TopoJsonObject;
use serde::{Deserialize, Serialize};
use uast_core::{Envelope, Position, Tree};

/// What a TopoJSON topology holds: its shared arcs, decoded to positions (a
/// quantized topology's delta-encoded integers are summed and transformed), its
/// named objects, the quantization transform and the bounding box.
///
/// The tree is the JSON tree under the language `code:topojson`; the body
/// carries `arc_count` and `arcs_ok`, whether every arc reference in every
/// object names an arc that exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopoJson {
    pub tree: Tree,
    /// `(scale, translate)`, each as an XY position.
    pub transform: Option<(Position, Position)>,
    pub bbox: Option<Envelope>,
    pub arcs: Vec<Vec<Position>>,
    pub objects: Vec<TopoJsonObject>,
    pub arcs_ok: bool,
}
