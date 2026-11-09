//! The URDF entry point.

use serde::{Deserialize, Serialize};

use crate::{RobotDocument, RobotError};

/// A reader for URDF, ROS's Unified Robot Description Format.
///
/// The document is read as XML by `uast-xml` first, so the tree keeps every
/// byte, and then the elements URDF defines are re-typed into the `model`
/// dialect:
///
/// - `robot` is the `Model`;
/// - each `link` is a `Body`, its `inertial` an `Inertia` carrying `mass`,
///   and each visual's and collision's `geometry` a `Geometry` carrying its
///   `kind` and `role`;
/// - each `joint` is a `Joint` carrying its `kind`, `parent`, `child` and
///   `reference_ok`;
/// - each `origin` is a `Frame`.
///
/// Numbers are SI with angles in radians, as URDF fixes them. Elements URDF
/// does not define (`gazebo`, `transmission` details, xacro) stay XML.
///
/// The rules a robot breaks are listed in [`RobotDocument::issues`], and
/// the robot is still read: duplicate link or joint names, joints, mimics
/// and transmissions that name nothing, an undefined material, values that
/// are not numbers, a negative mass, impossible moments of inertia, a
/// lower limit above the upper, a revolute or prismatic joint without
/// limits, a link with two parents, a loop, and more than one root link.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UrdfParser;

impl UrdfParser {
    /// Reads one document.
    pub fn parse(source: &str) -> Result<RobotDocument, RobotError> {
        crate::urdf_reader::read(source)
    }
}
