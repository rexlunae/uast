//! One coordinate value, held exactly.

use serde::{Deserialize, Serialize};
use std::fmt;

/// One ordinate of a position: an IEEE 754 double, held as its bits.
///
/// Every geospatial format either writes a double (WKB, a shapefile, a
/// GeoPackage) or a decimal that a reader turns into one (GeoJSON, WKT, KML).
/// Holding the bits rather than an `f64` keeps `Eq` and `Hash` on every type that
/// contains a position, and keeps a `NaN` — which WKB writes for the ordinates of
/// an empty point — as the exact value the file held. Two ordinates are equal
/// when their bits are, so `0.0` and `-0.0` are different ordinates, as they are
/// different bytes in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Ordinate(u64);

impl Ordinate {
    /// The ordinate a double names.
    pub const fn new(value: f64) -> Self {
        Self(value.to_bits())
    }

    /// The ordinate whose IEEE 754 bits these are, as a binary format stores it.
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    /// The value.
    pub const fn value(self) -> f64 {
        f64::from_bits(self.0)
    }

    /// The IEEE 754 bits.
    pub const fn bits(self) -> u64 {
        self.0
    }

    /// Whether this is a NaN, which WKB uses to mark an empty point.
    pub const fn is_nan(self) -> bool {
        self.value().is_nan()
    }
}

impl From<f64> for Ordinate {
    fn from(value: f64) -> Self {
        Self::new(value)
    }
}

impl fmt::Display for Ordinate {
    /// The shortest decimal that reads back as the same double, which is what a
    /// binary format's tree records as an ordinate's `value`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value())
    }
}

#[cfg(test)]
mod tests {
    use super::Ordinate;

    #[test]
    fn the_decimal_reads_back_as_the_same_double() {
        for value in [0.1, -122.419_416, 1e-300, 4.0e15, f64::MAX, -0.0] {
            let ordinate = Ordinate::new(value);
            let text = ordinate.to_string();
            let back: f64 = text.parse().expect("a decimal");
            assert_eq!(Ordinate::new(back), ordinate, "{text}");
        }
        assert_eq!(Ordinate::new(37.5).to_string(), "37.5");
    }

    #[test]
    fn a_nan_survives_and_signed_zeros_differ() {
        let empty = Ordinate::from_bits(0x7FF8_0000_0000_0000);
        assert!(empty.is_nan());
        assert_eq!(empty, Ordinate::from_bits(empty.bits()));
        assert_ne!(Ordinate::new(0.0), Ordinate::new(-0.0));
    }
}
