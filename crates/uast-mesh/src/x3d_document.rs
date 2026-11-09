//! An X3D scene as a tree and as tables.

use serde::{Deserialize, Serialize};
use uast_core::Tree;

use crate::{X3dGeometry, X3dIssue, X3dProfile};

/// An X3D scene in its XML encoding, read.
///
/// The tree is the document's XML tree with X3D's nodes re-typed into the
/// `mesh` dialect: the `X3D` root is an `Asset`, its `head` a `Header`, the
/// `Scene` a `Scene`, a grouping node (`Transform`, `Group`, `Switch` and
/// the rest) a `SceneNode`, a `Shape` a `Group`, a geometry node a
/// `Primitive`, a `Coordinate` an `Accessor`, and a `Normal` and a
/// `TextureCoordinate` the kinds of those names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct X3dDocument {
    pub tree: Tree,
    /// The profile the scene declares; `None` when it names none or one
    /// X3D does not define.
    pub profile: Option<X3dProfile>,
    /// The X3D version, `3.3`.
    pub version: Option<String>,
    /// The geometry nodes the scene defines, in document order; a `USE`
    /// of one is a `Primitive` in the tree but not another row here.
    pub geometries: Vec<X3dGeometry>,
    /// The rules the scene breaks, in document order.
    pub issues: Vec<X3dIssue>,
}
