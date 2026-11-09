//! The MJCF entry point.

use serde::{Deserialize, Serialize};

use crate::{RobotDocument, RobotError};

/// A reader for MJCF, MuJoCo's modelling format.
///
/// The document is read as XML by `uast-xml` first, so the tree keeps every
/// byte, and then the elements MJCF defines are re-typed into the `model`
/// dialect:
///
/// - `mujoco` is the `Model`;
/// - each `body` is a `Body`, its `inertial` an `Inertia` carrying `mass`,
///   and each `geom` a `Geometry` carrying its `kind`;
/// - each `joint` and `freejoint` is a `Joint` carrying its `kind`, and its
///   body and that body's parent as `child` and `parent`;
/// - each `site` and `frame` is a `Frame`.
///
/// Attributes an element leaves out are taken from its `default` class, as
/// MuJoCo does. A `hinge` is `Revolute` when it is limited and `Continuous`
/// when it is not. Joint ranges are in the unit the `compiler`'s `angle`
/// names, degrees unless it says radians.
///
/// The rules a model breaks are listed in [`RobotDocument::issues`], and
/// the model is still read: duplicate names within a kind, classes and
/// names (in actuators, sensors, equalities, contacts, tendons and geoms)
/// that name nothing, values that are not numbers, a negative mass,
/// impossible moments of inertia and an inverted range. A model that
/// includes, replicates or attaches other content may name things defined
/// there, so its references are not checked.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MjcfParser;

impl MjcfParser {
    /// Reads one document.
    pub fn parse(source: &str) -> Result<RobotDocument, RobotError> {
        crate::mjcf_reader::read(source)
    }
}
