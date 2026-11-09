//! A claim a geometry breaks.

use super::{CoordinateDimension, GeometryKind, RingOrientation};
use serde::{Deserialize, Serialize};
use std::fmt;

/// One structural rule of the Simple Features model that a geometry breaks.
///
/// These are the rules a reader can check without computational geometry: a
/// ring closes, a part has enough positions, the positions share a dimension.
/// Every issue says where it is as a `path` of child indexes from the geometry
/// down — `[1, 0]` is the first ring of the second polygon of a multipolygon — so
/// a reader can put the verdict on the node it belongs to.
///
/// Readers keep a geometry that breaks a rule and report the issue, as the disk
/// readers keep a header whose checksum fails: what the file holds is still what
/// it holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeometryIssue {
    /// A ring's first and last positions differ.
    RingNotClosed { path: Vec<usize> },
    /// A part has fewer positions than its kind needs: two for a line string,
    /// four for a ring, three (and an odd number) for a circular string.
    TooFewPositions {
        path: Vec<usize>,
        kind: GeometryKind,
        found: usize,
        needed: usize,
    },
    /// A circular string's positions do not come in arcs: its count is even.
    BrokenArcs { path: Vec<usize>, found: usize },
    /// A position's dimension differs from the geometry's first position.
    MixedDimensions {
        path: Vec<usize>,
        expected: CoordinateDimension,
        found: CoordinateDimension,
    },
    /// A ring winds the other way from what the format asks. Only a reader knows
    /// the format's rule, so the model never reports this itself.
    WrongOrientation {
        path: Vec<usize>,
        expected: RingOrientation,
        found: RingOrientation,
    },
    /// A triangle's ring has other than four positions.
    NotATriangle { path: Vec<usize>, found: usize },
    /// A triangle has more than its one ring: a triangle has no holes.
    TriangleWithHoles { path: Vec<usize>, rings: usize },
    /// A part's kind is not one its parent may hold: a point in a compound
    /// curve, a polygon in a multicurve.
    WrongPartKind {
        path: Vec<usize>,
        parent: GeometryKind,
        found: GeometryKind,
    },
    /// A compound curve's segment does not start where the one before it ends.
    /// The path is the later segment's.
    SegmentsNotJoined { path: Vec<usize> },
}

impl GeometryIssue {
    /// Where the issue is, as child indexes from the geometry down.
    pub fn path(&self) -> &[usize] {
        match self {
            Self::RingNotClosed { path }
            | Self::TooFewPositions { path, .. }
            | Self::BrokenArcs { path, .. }
            | Self::MixedDimensions { path, .. }
            | Self::WrongOrientation { path, .. }
            | Self::NotATriangle { path, .. }
            | Self::TriangleWithHoles { path, .. }
            | Self::WrongPartKind { path, .. }
            | Self::SegmentsNotJoined { path } => path,
        }
    }
}

impl fmt::Display for GeometryIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RingNotClosed { path } => write!(f, "ring at {path:?} is not closed"),
            Self::TooFewPositions {
                path,
                kind,
                found,
                needed,
            } => write!(
                f,
                "{kind} at {path:?} has {found} positions and needs {needed}"
            ),
            Self::BrokenArcs { path, found } => write!(
                f,
                "circular string at {path:?} has {found} positions, which is not a run of arcs"
            ),
            Self::MixedDimensions {
                path,
                expected,
                found,
            } => write!(
                f,
                "position at {path:?} is {found} in an {expected} geometry"
            ),
            Self::WrongOrientation {
                path,
                expected,
                found,
            } => write!(
                f,
                "ring at {path:?} is {} and should be {}",
                found.name(),
                expected.name()
            ),
            Self::NotATriangle { path, found } => {
                write!(f, "triangle at {path:?} has {found} positions, not 4")
            }
            Self::TriangleWithHoles { path, rings } => {
                write!(f, "triangle at {path:?} has {rings} rings, not 1")
            }
            Self::WrongPartKind {
                path,
                parent,
                found,
            } => write!(f, "{found} at {path:?} cannot be a part of a {parent}"),
            Self::SegmentsNotJoined { path } => write!(
                f,
                "segment at {path:?} does not start where the segment before it ends"
            ),
        }
    }
}
