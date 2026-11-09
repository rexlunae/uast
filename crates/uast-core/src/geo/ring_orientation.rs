//! Which way a ring winds.

use super::Position;
use serde::{Deserialize, Serialize};

/// The direction a ring's positions go round, seen with x to the right and y up.
///
/// RFC 7946 asks exterior rings to be counter-clockwise and holes clockwise (the
/// right-hand rule); a shapefile asks the opposite; WKT and WKB ask nothing. So
/// the orientation is a fact a reader reports, and whether it is *right* depends
/// on the format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RingOrientation {
    CounterClockwise,
    Clockwise,
    /// The ring encloses no area: too few positions, or all on one line.
    Degenerate,
}

impl RingOrientation {
    /// The orientation of a ring, from the sign of its shoelace area over x and y.
    pub fn of(ring: &[Position]) -> Self {
        if ring.len() < 3 {
            return Self::Degenerate;
        }
        let twice_area: f64 = ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(a, b)| a.x.value() * b.y.value() - b.x.value() * a.y.value())
            .sum();
        if twice_area > 0.0 {
            Self::CounterClockwise
        } else if twice_area < 0.0 {
            Self::Clockwise
        } else {
            Self::Degenerate
        }
    }

    /// The name, for messages and attributes.
    pub const fn name(self) -> &'static str {
        match self {
            Self::CounterClockwise => "counterclockwise",
            Self::Clockwise => "clockwise",
            Self::Degenerate => "degenerate",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RingOrientation;
    use crate::geo::Position;

    fn ring(points: &[(f64, f64)]) -> Vec<Position> {
        points.iter().map(|&(x, y)| Position::xy(x, y)).collect()
    }

    #[test]
    fn the_shoelace_says_which_way() {
        let square = ring(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]);
        assert_eq!(
            RingOrientation::of(&square),
            RingOrientation::CounterClockwise
        );
        let reversed: Vec<_> = square.iter().rev().copied().collect();
        assert_eq!(RingOrientation::of(&reversed), RingOrientation::Clockwise);
        let line = ring(&[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (0.0, 0.0)]);
        assert_eq!(RingOrientation::of(&line), RingOrientation::Degenerate);
        assert_eq!(
            RingOrientation::of(&ring(&[(0.0, 0.0)])),
            RingOrientation::Degenerate
        );
    }
}
