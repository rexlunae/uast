//! How many ordinates a position has, and what they mean.

use serde::{Deserialize, Serialize};
use std::fmt;

/// The ordinates a position carries.
///
/// A third ordinate is either a height (`Z`) or a measure (`M`) — a distance
/// along a route, a time — and the two are not interchangeable, so a
/// three-ordinate position is two different dimensions. GeoJSON has no `M`, so
/// its third ordinate is always `Z`; WKT and WKB say which they mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CoordinateDimension {
    /// Two ordinates: x and y (easting and northing, or the two angles).
    Xy,
    /// A height as the third ordinate.
    Xyz,
    /// A measure as the third ordinate.
    Xym,
    /// A height and a measure.
    Xyzm,
}

impl CoordinateDimension {
    /// The dimension with and without each optional ordinate.
    pub const fn of(has_z: bool, has_m: bool) -> Self {
        match (has_z, has_m) {
            (false, false) => Self::Xy,
            (true, false) => Self::Xyz,
            (false, true) => Self::Xym,
            (true, true) => Self::Xyzm,
        }
    }

    /// Whether a position has a height.
    pub const fn has_z(self) -> bool {
        matches!(self, Self::Xyz | Self::Xyzm)
    }

    /// Whether a position has a measure.
    pub const fn has_m(self) -> bool {
        matches!(self, Self::Xym | Self::Xyzm)
    }

    /// How many ordinates a position has.
    pub const fn ordinates(self) -> usize {
        2 + self.has_z() as usize + self.has_m() as usize
    }

    /// What ISO WKB adds to a geometry's type code for this dimension: 1000 for
    /// `Z`, 2000 for `M`, 3000 for both.
    pub const fn iso_wkb_offset(self) -> u32 {
        match self {
            Self::Xy => 0,
            Self::Xyz => 1000,
            Self::Xym => 2000,
            Self::Xyzm => 3000,
        }
    }

    /// The dimension an ISO WKB type code's thousands digit names.
    pub const fn of_iso_wkb_offset(thousands: u32) -> Option<Self> {
        Some(match thousands {
            0 => Self::Xy,
            1 => Self::Xyz,
            2 => Self::Xym,
            3 => Self::Xyzm,
            _ => return None,
        })
    }

    /// The keyword WKT writes after a geometry's tag: none, `Z`, `M` or `ZM`.
    pub const fn wkt_keyword(self) -> Option<&'static str> {
        match self {
            Self::Xy => None,
            Self::Xyz => Some("Z"),
            Self::Xym => Some("M"),
            Self::Xyzm => Some("ZM"),
        }
    }

    /// The dimension a WKT keyword names, ignoring case as WKT does.
    pub fn of_wkt_keyword(keyword: &str) -> Option<Self> {
        Some(match keyword.to_ascii_uppercase().as_str() {
            "Z" => Self::Xyz,
            "M" => Self::Xym,
            "ZM" => Self::Xyzm,
            _ => return None,
        })
    }
}

impl fmt::Display for CoordinateDimension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Xy => "XY",
            Self::Xyz => "XYZ",
            Self::Xym => "XYM",
            Self::Xyzm => "XYZM",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::CoordinateDimension;

    const ALL: [CoordinateDimension; 4] = [
        CoordinateDimension::Xy,
        CoordinateDimension::Xyz,
        CoordinateDimension::Xym,
        CoordinateDimension::Xyzm,
    ];

    #[test]
    fn a_measure_is_not_a_height() {
        assert_eq!(CoordinateDimension::Xyz.ordinates(), 3);
        assert_eq!(CoordinateDimension::Xym.ordinates(), 3);
        assert_ne!(CoordinateDimension::Xyz, CoordinateDimension::Xym);
        assert_eq!(CoordinateDimension::Xyzm.ordinates(), 4);
    }

    #[test]
    fn every_spelling_round_trips() {
        for dimension in ALL {
            assert_eq!(
                CoordinateDimension::of(dimension.has_z(), dimension.has_m()),
                dimension
            );
            assert_eq!(
                CoordinateDimension::of_iso_wkb_offset(dimension.iso_wkb_offset() / 1000),
                Some(dimension)
            );
            if let Some(keyword) = dimension.wkt_keyword() {
                assert_eq!(
                    CoordinateDimension::of_wkt_keyword(keyword),
                    Some(dimension)
                );
                assert_eq!(
                    CoordinateDimension::of_wkt_keyword(&keyword.to_ascii_lowercase()),
                    Some(dimension)
                );
            }
        }
        assert_eq!(CoordinateDimension::of_wkt_keyword("Q"), None);
        assert_eq!(CoordinateDimension::of_iso_wkb_offset(4), None);
    }
}
