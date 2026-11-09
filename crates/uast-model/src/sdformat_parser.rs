//! The SDFormat entry point.

use serde::{Deserialize, Serialize};

use crate::{RobotDocument, RobotError};

/// A reader for SDFormat, Gazebo's Simulation Description Format, from
/// version 1.4.
///
/// The document is read as XML by `uast-xml` first, so the tree keeps every
/// byte, and then the elements SDFormat defines are re-typed into the
/// `model` dialect:
///
/// - each `model`, nested or not, is a `Model`;
/// - each `link` is a `Body`, its `inertial` an `Inertia` carrying `mass`,
///   and each visual's and collision's `geometry` a `Geometry` carrying its
///   `kind` and `role`;
/// - each `joint` is a `Joint` carrying its `kind`, `parent`, `child` and
///   `reference_ok`;
/// - each `frame` and each `pose` is a `Frame`.
///
/// Names are scoped by model, and a nested model's are reached with `::`;
/// [`RigidBody::scope`](crate::RigidBody::scope) gives the path. A name in a
/// model that includes another file may come from that file, and is taken
/// as known.
///
/// The rules a model breaks are listed in [`RobotDocument::issues`], and
/// the model is still read: duplicate names, references (a joint's parent
/// or child, a pose's `relative_to`, a frame's `attached_to`, a model's
/// canonical link) that name nothing, values that are not numbers,
/// a negative mass, impossible moments of inertia, a lower limit above the
/// upper, a link with two parents, and a loop.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SdformatParser;

impl SdformatParser {
    /// Reads one document.
    pub fn parse(source: &str) -> Result<RobotDocument, RobotError> {
        crate::sdformat_reader::read(source)
    }
}
