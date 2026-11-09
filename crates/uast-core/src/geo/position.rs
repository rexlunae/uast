//! One coordinate tuple.

use super::{CoordinateDimension, Ordinate};
use serde::{Deserialize, Serialize};

/// One position: x and y, and a height and a measure when the dimension has them.
///
/// The dimension is not stored beside the ordinates, because it is the ordinates:
/// a position with a height *is* three-dimensional.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Position {
    pub x: Ordinate,
    pub y: Ordinate,
    pub z: Option<Ordinate>,
    pub m: Option<Ordinate>,
}

impl Position {
    /// A two-dimensional position.
    pub fn xy(x: f64, y: f64) -> Self {
        Self {
            x: x.into(),
            y: y.into(),
            z: None,
            m: None,
        }
    }

    /// A position with a height.
    pub fn xyz(x: f64, y: f64, z: f64) -> Self {
        Self {
            z: Some(z.into()),
            ..Self::xy(x, y)
        }
    }

    /// A position with a measure.
    pub fn xym(x: f64, y: f64, m: f64) -> Self {
        Self {
            m: Some(m.into()),
            ..Self::xy(x, y)
        }
    }

    /// A position with a height and a measure.
    pub fn xyzm(x: f64, y: f64, z: f64, m: f64) -> Self {
        Self {
            z: Some(z.into()),
            m: Some(m.into()),
            ..Self::xy(x, y)
        }
    }

    /// The position whose ordinates these are, in a dimension's order (x, y, then
    /// z, then m), or `None` when their number does not match the dimension.
    pub fn of_ordinates(dimension: CoordinateDimension, ordinates: &[Ordinate]) -> Option<Self> {
        if ordinates.len() != dimension.ordinates() {
            return None;
        }
        let mut rest = ordinates[2..].iter().copied();
        let z = dimension.has_z().then(|| rest.next()).flatten();
        let m = dimension.has_m().then(|| rest.next()).flatten();
        Some(Self {
            x: ordinates[0],
            y: ordinates[1],
            z,
            m,
        })
    }

    /// The ordinates in order: x, y, then z and m where present.
    pub fn ordinates(&self) -> impl Iterator<Item = Ordinate> {
        [Some(self.x), Some(self.y), self.z, self.m]
            .into_iter()
            .flatten()
    }

    /// The dimension, which the ordinates present decide.
    pub const fn dimension(&self) -> CoordinateDimension {
        CoordinateDimension::of(self.z.is_some(), self.m.is_some())
    }

    /// Whether every ordinate is a NaN, which is how WKB writes an empty point.
    pub fn is_empty_marker(&self) -> bool {
        self.ordinates().all(Ordinate::is_nan)
    }

    /// Whether two positions name the same place: the same dimension and equal
    /// values. Unlike `==`, which compares the stored bits so a tree round-trips,
    /// this takes `-0` and `0` as one value, which is what a ring's closure means.
    pub fn same_place(&self, other: &Self) -> bool {
        self.dimension() == other.dimension()
            && self
                .ordinates()
                .zip(other.ordinates())
                .all(|(a, b)| a.value() == b.value())
    }
}

#[cfg(test)]
mod tests {
    use super::Position;
    use crate::geo::{CoordinateDimension, Ordinate};

    #[test]
    fn a_signed_zero_is_the_same_place() {
        let (zero, negative) = (Position::xy(0.0, 0.0), Position::xy(-0.0, 0.0));
        assert_ne!(zero, negative, "the bits differ");
        assert!(zero.same_place(&negative));
        assert!(!zero.same_place(&Position::xyz(0.0, 0.0, 0.0)));
    }

    #[test]
    fn the_ordinates_decide_the_dimension() {
        assert_eq!(Position::xy(1.0, 2.0).dimension(), CoordinateDimension::Xy);
        assert_eq!(
            Position::xyz(1.0, 2.0, 3.0).dimension(),
            CoordinateDimension::Xyz
        );
        assert_eq!(
            Position::xym(1.0, 2.0, 3.0).dimension(),
            CoordinateDimension::Xym
        );
        assert_eq!(
            Position::xyzm(1.0, 2.0, 3.0, 4.0).dimension(),
            CoordinateDimension::Xyzm
        );
    }

    #[test]
    fn ordinates_read_in_the_dimension_order() {
        let ordinates = [1.0, 2.0, 7.0].map(Ordinate::new);
        let measured = Position::of_ordinates(CoordinateDimension::Xym, &ordinates).unwrap();
        assert_eq!(measured, Position::xym(1.0, 2.0, 7.0));
        assert_eq!(measured.ordinates().collect::<Vec<_>>(), ordinates);
        assert_eq!(
            Position::of_ordinates(CoordinateDimension::Xyzm, &ordinates),
            None
        );
    }

    #[test]
    fn an_all_nan_point_is_the_empty_marker() {
        assert!(Position::xy(f64::NAN, f64::NAN).is_empty_marker());
        assert!(!Position::xy(f64::NAN, 0.0).is_empty_marker());
    }
}
