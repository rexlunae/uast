//! A COLLADA document as a tree and as tables.

use serde::{Deserialize, Serialize};
use uast_core::{Decimal, Tree, Unit};

use crate::{ColladaGeometry, ColladaIssue, UpAxis};

/// A COLLADA document, read.
///
/// The tree is the document's XML tree with the elements COLLADA defines
/// for geometry and scenes re-typed into the `mesh` dialect: the root is an
/// `Asset`, its `asset` a `Header`, a `geometry` a `Group`, its `mesh` a
/// `Mesh`, a `source` an `Accessor`, a `triangles`, `polylist` or other
/// primitive a `Primitive`, a `visual_scene` a `Scene` and a `node` a
/// `SceneNode`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColladaDocument {
    pub tree: Tree,
    /// The schema version, `1.4.1`.
    pub version: Option<String>,
    /// The length of one unit of distance in metres, `1` when unstated.
    pub meter: Decimal,
    /// That length as a UCUM unit, when it is one: `[in_i]` for `0.0254`.
    pub unit: Option<Unit>,
    pub up_axis: UpAxis,
    pub geometries: Vec<ColladaGeometry>,
    /// The visual scene the document's `scene` instantiates, by id.
    pub scene: Option<String>,
    /// The rules the document breaks, in document order.
    pub issues: Vec<ColladaIssue>,
}
