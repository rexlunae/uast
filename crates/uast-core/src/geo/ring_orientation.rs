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
    ///
    /// The positions are taken relative to the first, so a small ring far from
    /// the origin (a building at 122° west) keeps its area instead of losing it
    /// to rounding between two nearly equal products.
    pub fn of(ring: &[Position]) -> Self {
        if ring.len() < 3 {
            return Self::Degenerate;
        }
        let (x0, y0) = (ring[0].x.value(), ring[0].y.value());
        let relative = |p: &Position| (p.x.value() - x0, p.y.value() - y0);
        let twice_area: f64 = ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(a, b)| {
                let ((ax, ay), (bx, by)) = (relative(a), relative(b));
                ax * by - bx * ay
            })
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

    #[test]
    fn a_small_ring_far_from_the_origin_keeps_its_winding() {
        let (x, y, side) = (-122.4194, 37.7749, 0.000001);
        let small = ring(&[
            (x, y),
            (x + side, y),
            (x + side, y + side),
            (x, y + side),
            (x, y),
        ]);
        assert_eq!(
            RingOrientation::of(&small),
            RingOrientation::CounterClockwise
        );
    }
}
