//! A bounding box.

use super::{CoordinateDimension, Ordinate, Position};
use serde::{Deserialize, Serialize};

/// The smallest and largest value of each ordinate: GeoJSON's `bbox`, a
/// shapefile's header and record boxes, a GeoPackage header's envelope.
///
/// The two corners have the same dimension. A box whose west edge is greater than
/// its east edge crosses the antimeridian, as RFC 7946 §5.2 writes one; such a box
/// contains the x values outside the interval between them, not inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Envelope {
    pub min: Position,
    pub max: Position,
}

impl Envelope {
    /// The box two corners name, when they have the same dimension.
    pub fn new(min: Position, max: Position) -> Option<Self> {
        (min.dimension() == max.dimension()).then_some(Self { min, max })
    }

    /// The smallest box around some positions, in the dimension they share.
    ///
    /// This is the planar box: x is ordered as a number, so the box never wraps.
    /// For longitudes, where 179° and -179° are 2° apart, use
    /// [`Envelope::of_geographic_positions`].
    ///
    /// `None` when there are none, when they do not share a dimension, or when one
    /// holds a NaN (the empty marker), because a box cannot bound "no value".
    pub fn of_positions<'a>(positions: impl IntoIterator<Item = &'a Position>) -> Option<Self> {
        let mut positions = positions.into_iter();
        let first = *positions.next()?;
        if first.ordinates().any(Ordinate::is_nan) {
            return None;
        }
        let dimension = first.dimension();
        let mut min: Vec<f64> = first.ordinates().map(Ordinate::value).collect();
        let mut max = min.clone();
        for position in positions {
            if position.dimension() != dimension || position.ordinates().any(Ordinate::is_nan) {
                return None;
            }
            for (index, ordinate) in position.ordinates().enumerate() {
                min[index] = min[index].min(ordinate.value());
                max[index] = max[index].max(ordinate.value());
            }
        }
        let corner = |values: &[f64]| {
            let ordinates: Vec<Ordinate> = values.iter().copied().map(Ordinate::new).collect();
            Position::of_ordinates(dimension, &ordinates)
        };
        Some(Self {
            min: corner(&min)?,
            max: corner(&max)?,
        })
    }

    /// The smallest box around some positions whose x is a longitude in degrees.
    ///
    /// The x extent is the shortest arc of the circle that covers every
    /// longitude: the complement of the widest gap between them. When that gap
    /// is not the one across the antimeridian, the box crosses it, with its west
    /// edge greater than its east edge, as RFC 7946 §5.2 writes one. A longitude
    /// outside -180..=180 is not on the circle, so the planar box is given.
    pub fn of_geographic_positions<'a>(
        positions: impl IntoIterator<Item = &'a Position> + Clone,
    ) -> Option<Self> {
        let mut planar = Self::of_positions(positions.clone())?;
        let mut longitudes: Vec<f64> = positions.into_iter().map(|p| p.x.value()).collect();
        if longitudes.iter().any(|x| !(-180.0..=180.0).contains(x)) {
            return Some(planar);
        }
        longitudes.sort_by(f64::total_cmp);
        longitudes.dedup();
        let across = longitudes[0] + 360.0 - longitudes[longitudes.len() - 1];
        let widest = longitudes
            .windows(2)
            .map(|pair| (pair[1] - pair[0], pair[0], pair[1]))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((gap, east, west)) = widest
            && gap > across
        {
            planar.min.x = Ordinate::new(west);
            planar.max.x = Ordinate::new(east);
        }
        Some(planar)
    }

    /// The dimension of both corners.
    pub const fn dimension(&self) -> CoordinateDimension {
        self.min.dimension()
    }

    /// Whether the box crosses the antimeridian: its west edge is east of its east edge.
    pub fn crosses_antimeridian(&self) -> bool {
        self.min.x.value() > self.max.x.value()
    }

    /// Whether a position is inside the box or on its edge, reading every axis as
    /// a plain interval from minimum to maximum: x never wraps, so a box whose
    /// minimum is above its maximum contains nothing. This is how a box without a
    /// geographic CRS (a shapefile's, a GeoPackage header's) is read. Only the
    /// ordinates both have are compared.
    pub fn contains_planar(&self, position: &Position) -> bool {
        (self.min.x.value()..=self.max.x.value()).contains(&position.x.value())
            && self.within_y_z_m(position)
    }

    /// Whether a position is inside the box or on its edge. Only the ordinates both
    /// have are compared, so a two-dimensional box bounds a position with a height.
    /// A box that [crosses the antimeridian](Self::crosses_antimeridian) wraps x;
    /// for a box with no geographic CRS, use [`Envelope::contains_planar`].
    pub fn contains(&self, position: &Position) -> bool {
        let x = position.x.value();
        let (west, east) = (self.min.x.value(), self.max.x.value());
        let x_inside = if self.crosses_antimeridian() {
            x >= west || x <= east
        } else {
            (west..=east).contains(&x)
        };
        x_inside && self.within_y_z_m(position)
    }

    /// Whether a position's y, and its z and m where the box has them too, lie
    /// within the box's intervals.
    fn within_y_z_m(&self, position: &Position) -> bool {
        let within = |value: Option<Ordinate>, low: Option<Ordinate>, high: Option<Ordinate>| match (
            value, low, high,
        ) {
            (Some(value), Some(low), Some(high)) => {
                (low.value()..=high.value()).contains(&value.value())
            }
            _ => true,
        };
        (self.min.y.value()..=self.max.y.value()).contains(&position.y.value())
            && within(position.z, self.min.z, self.max.z)
            && within(position.m, self.min.m, self.max.m)
    }
}

#[cfg(test)]
mod tests {
    use super::Envelope;
    use crate::geo::Position;

    #[test]
    fn a_planar_box_never_wraps() {
        let inverted = Envelope::new(Position::xy(10.0, 0.0), Position::xy(0.0, 10.0)).unwrap();
        assert!(inverted.contains(&Position::xy(15.0, 5.0)));
        assert!(!inverted.contains_planar(&Position::xy(15.0, 5.0)));
        let plain = Envelope::new(Position::xy(0.0, 0.0), Position::xy(10.0, 10.0)).unwrap();
        assert!(plain.contains_planar(&Position::xyz(5.0, 5.0, 100.0)));
    }

    #[test]
    fn the_box_bounds_its_positions() {
        let points = [
            Position::xyz(1.0, 5.0, 10.0),
            Position::xyz(-3.0, 2.0, 20.0),
            Position::xyz(4.0, -1.0, 15.0),
        ];
        let envelope = Envelope::of_positions(&points).unwrap();
        assert_eq!(envelope.min, Position::xyz(-3.0, -1.0, 10.0));
        assert_eq!(envelope.max, Position::xyz(4.0, 5.0, 20.0));
        assert!(points.iter().all(|point| envelope.contains(point)));
        assert!(!envelope.contains(&Position::xyz(0.0, 0.0, 30.0)));
        assert!(
            envelope.contains(&Position::xy(0.0, 0.0)),
            "no height to compare"
        );
    }

    #[test]
    fn mixed_or_empty_input_has_no_box() {
        assert_eq!(Envelope::of_positions(&[]), None);
        assert_eq!(
            Envelope::of_positions(&[Position::xy(0.0, 0.0), Position::xyz(1.0, 1.0, 1.0)]),
            None
        );
        assert_eq!(
            Envelope::of_positions(&[Position::xy(f64::NAN, f64::NAN)]),
            None
        );
        assert_eq!(
            Envelope::new(Position::xy(0.0, 0.0), Position::xyz(1.0, 1.0, 1.0)),
            None
        );
    }

    #[test]
    fn positions_either_side_of_the_dateline_get_a_narrow_box() {
        let points = [Position::xy(179.0, 0.0), Position::xy(-179.0, 1.0)];
        let planar = Envelope::of_positions(&points).unwrap();
        assert!(planar.contains(&Position::xy(0.0, 0.5)));

        let geographic = Envelope::of_geographic_positions(&points).unwrap();
        assert_eq!(geographic.min, Position::xy(179.0, 0.0));
        assert_eq!(geographic.max, Position::xy(-179.0, 1.0));
        assert!(geographic.crosses_antimeridian());
        assert!(!geographic.contains(&Position::xy(0.0, 0.5)));
        assert!(points.iter().all(|point| geographic.contains(point)));

        // Positions that do not straddle the dateline keep the planar box.
        let near = [Position::xy(10.0, 0.0), Position::xy(20.0, 1.0)];
        assert_eq!(
            Envelope::of_geographic_positions(&near),
            Envelope::of_positions(&near)
        );
    }

    #[test]
    fn a_box_across_the_antimeridian_wraps() {
        // RFC 7946 §5.2's example: the Fiji box, from 177° east to 178° west.
        let fiji = Envelope::new(Position::xy(177.0, -20.0), Position::xy(-178.0, -16.0)).unwrap();
        assert!(fiji.crosses_antimeridian());
        assert!(fiji.contains(&Position::xy(179.5, -18.0)));
        assert!(fiji.contains(&Position::xy(-179.5, -18.0)));
        assert!(!fiji.contains(&Position::xy(0.0, -18.0)));
    }
}
