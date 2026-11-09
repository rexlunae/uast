//! A robot or mechanism as a tree and as tables.

use serde::{Deserialize, Serialize};
use uast_core::Tree;

use crate::{ModelIssue, RigidBody, RigidJoint, RobotFormat};

/// A URDF, SDFormat or MJCF document, read.
///
/// The tree is the XML tree with the elements the format defines re-typed
/// into the `model` dialect; the tables list the bodies and joints in
/// document order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RobotDocument {
    pub tree: Tree,
    pub format: RobotFormat,
    /// SDFormat's `version`, `1.9`; `None` for the other formats.
    pub version: Option<String>,
    /// The robot's or MJCF model's name; for SDFormat, the first model's.
    pub name: Option<String>,
    pub bodies: Vec<RigidBody>,
    pub joints: Vec<RigidJoint>,
    /// The rules the model breaks, in document order.
    pub issues: Vec<ModelIssue>,
}
