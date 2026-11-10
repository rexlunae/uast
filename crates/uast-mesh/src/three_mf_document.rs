//! A 3MF package's model as a tree and as tables.

use serde::{Deserialize, Serialize};
use uast_core::{Tree, Unit};

use crate::{ThreeMfIssue, ThreeMfItem, ThreeMfObject};

/// The 3D model of a 3MF package, read.
///
/// The tree is the model part's XML tree with the elements 3MF Core defines
/// re-typed into the `mesh` dialect: the `model` is a `Mesh`, an `object` a
/// `Group`, a `vertex` a `Vertex`, a `triangle` a `Face`, the `build` a
/// `Scene`, and a build `item` or a `component` a `SceneNode`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreeMfDocument {
    pub tree: Tree,
    /// The model part's name in the package, `/3D/3dmodel.model`; `None`
    /// when the model was read on its own.
    pub part: Option<String>,
    /// The model's unit, millimetres when it states none.
    pub unit: Unit,
    pub objects: Vec<ThreeMfObject>,
    pub items: Vec<ThreeMfItem>,
    /// The rules the model breaks, in document order.
    pub issues: Vec<ThreeMfIssue>,
}
