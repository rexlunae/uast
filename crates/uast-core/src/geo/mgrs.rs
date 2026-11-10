//! A Military Grid Reference System reference.

use super::{Ordinate, Utm};
use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// The latitude bands, 8° each from 80° south, with X stretched to 84° north.
const BANDS: &[u8; 20] = b"CDEFGHJKLMNPQRSTUVWX";
/// The 100 km column letters, in three sets that repeat every three zones.
const COLUMNS: [&[u8; 8]; 3] = [b"STUVWXYZ", b"ABCDEFGH", b"JKLMNPQR"];
/// The 100 km row letters, which repeat every 2000 km and start five letters on
/// in even zones.
const ROWS: &[u8; 20] = b"ABCDEFGHJKLMNPQRSTUV";

/// An MGRS reference on WGS 84: `31U DQ 48251 11932`, a UTM zone and latitude
/// band, a 100 km square, and an easting and northing within it to a precision
/// of 1 to 5 digits (10 km down to 1 m). A reference names the south-west corner
/// of its square at that precision.
///
/// The polar UPS areas (bands A, B, Y and Z) are not covered.
///
/// The parts are private so that every value is a well-formed reference: one
/// is made by reading text or from a longitude and latitude.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Mgrs {
    zone: u8,
    band: char,
    column: char,
    row: char,
    easting: u32,
    northing: u32,
    precision: u8,
}

impl Mgrs {
    /// The UTM zone, 1 to 60.
    pub const fn zone(&self) -> u8 {
        self.zone
    }

    /// The latitude band letter, C to X.
    pub const fn band(&self) -> char {
        self.band
    }

    /// The 100 km square's column and row letters.
    pub const fn square(&self) -> (char, char) {
        (self.column, self.row)
    }

    /// The easting and northing within the square, at [`Mgrs::precision`] digits.
    pub const fn offset(&self) -> (u32, u32) {
        (self.easting, self.northing)
    }

    /// Digits for each of easting and northing, 0 (the 100 km square) to 5 (1 m).
    pub const fn precision(&self) -> u8 {
        self.precision
    }

    /// The reference to a precision of 0 to 5 digits for a longitude and latitude.
    pub fn from_lon_lat(longitude: f64, latitude: f64, precision: u8) -> Option<Self> {
        if precision > 5 {
            return None;
        }
        let utm = Utm::from_lon_lat(longitude, latitude)?;
        let band_index = (((latitude + 80.0) / 8.0).floor() as usize).min(19);
        let (easting, northing) = (utm.easting.value(), utm.northing.value());
        let column_index = (easting / 100_000.0).floor() as usize;
        let row_index = ((northing / 100_000.0).floor() as usize
            + if utm.zone.is_multiple_of(2) { 5 } else { 0 })
            % 20;
        let scale = 10f64.powi(5 - i32::from(precision));
        Some(Self {
            zone: utm.zone,
            band: char::from(BANDS[band_index]),
            column: char::from(
                *COLUMNS[usize::from(utm.zone % 3)].get(column_index.checked_sub(1)?)?,
            ),
            row: char::from(ROWS[row_index]),
            easting: ((easting % 100_000.0) / scale).floor() as u32,
            northing: ((northing % 100_000.0) / scale).floor() as u32,
            precision,
        })
    }

    /// The UTM position of the reference's south-west corner.
    pub fn to_utm(&self) -> Option<Utm> {
        let column = COLUMNS[usize::from(self.zone % 3)]
            .iter()
            .position(|&c| char::from(c) == self.column)?;
        let row = ROWS.iter().position(|&c| char::from(c) == self.row)?;
        let offset = if self.zone.is_multiple_of(2) { 5 } else { 0 };
        let scale = 10f64.powi(5 - i32::from(self.precision));
        let easting = (column + 1) as f64 * 100_000.0 + f64::from(self.easting) * scale;
        let within =
            ((row + 20 - offset) % 20) as f64 * 100_000.0 + f64::from(self.northing) * scale;

        // The row letters repeat every 2000 km; the band says which repeat.
        let band = BANDS.iter().position(|&c| char::from(c) == self.band)?;
        let band_south = -80.0 + 8.0 * band as f64;
        let north = band_south >= 0.0;
        let central = f64::from(self.zone - 1) * 6.0 - 180.0 + 3.0;
        let floor = Utm::in_zone(central, band_south, self.zone)?
            .northing
            .value();
        // Away from the central meridian a parallel bends towards the pole, so
        // in the south the band's lowest northing is below this estimate; one
        // square of slack covers it, and a band is far shorter than 2000 km.
        let floor = (floor / 100_000.0).floor() * 100_000.0 - 100_000.0;
        let mut northing = within;
        while northing < floor {
            northing += 2_000_000.0;
        }
        Some(Utm {
            zone: self.zone,
            north,
            easting: Ordinate::new(easting),
            northing: Ordinate::new(northing),
        })
    }

    /// Whether the reference's cell reaches into its latitude band: the row
    /// letters name a square in every 2000 km, so a row that the band never
    /// crosses names no place in it.
    ///
    /// The band's northings are taken at the central meridian and six degrees
    /// either side, which covers the widened Norway and Svalbard zones.
    fn in_band(&self) -> bool {
        let Some(utm) = self.to_utm() else {
            return false;
        };
        let Some(band) = BANDS.iter().position(|&c| char::from(c) == self.band) else {
            return false;
        };
        let south = -80.0 + 8.0 * band as f64;
        let north = if self.band == 'X' { 84.0 } else { south + 8.0 };
        let central = f64::from(self.zone - 1) * 6.0 - 180.0 + 3.0;
        // A southern band's northern edge at the equator is 10 000 km in the
        // southern frame.
        let northing_at = |longitude: f64, latitude: f64| {
            Utm::in_zone(longitude, latitude, self.zone).map(|at| {
                at.northing.value()
                    + if !utm.north && at.north {
                        10_000_000.0
                    } else {
                        0.0
                    }
            })
        };
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for offset in [-6.0, 0.0, 6.0] {
            for latitude in [south, north] {
                let Some(northing) = northing_at(central + offset, latitude) else {
                    return false;
                };
                low = low.min(northing);
                high = high.max(northing);
            }
        }
        let cell = 10f64.powi(5 - i32::from(self.precision));
        let bottom = utm.northing.value();
        bottom < high && bottom + cell > low
    }

    /// The longitude and latitude of the reference's south-west corner.
    pub fn to_lon_lat(&self) -> Option<(f64, f64)> {
        self.to_utm()?.to_lon_lat()
    }
}

impl FromStr for Mgrs {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let refused = || LanguageError(format!("{value:?} is not an MGRS reference"));
        let text: String = value
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_uppercase();
        let zone_length = text.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=2).contains(&zone_length) {
            return Err(refused());
        }
        let zone: u8 = text[..zone_length].parse().map_err(|_| refused())?;
        let rest = &text.as_bytes()[zone_length..];
        if !(1..=60).contains(&zone) || rest.len() < 3 {
            return Err(refused());
        }
        let (band, column, row) = (rest[0], rest[1], rest[2]);
        let digits = &rest[3..];
        if !BANDS.contains(&band)
            || !COLUMNS[usize::from(zone % 3)].contains(&column)
            || !ROWS.contains(&row)
            || !digits.len().is_multiple_of(2)
            || digits.len() > 10
            || !digits.iter().all(u8::is_ascii_digit)
        {
            return Err(refused());
        }
        let half = digits.len() / 2;
        let number = |part: &[u8]| -> u32 {
            std::str::from_utf8(part)
                .ok()
                .and_then(|text| text.parse().ok())
                .unwrap_or(0)
        };
        let reference = Self {
            zone,
            band: char::from(band),
            column: char::from(column),
            row: char::from(row),
            easting: number(&digits[..half]),
            northing: number(&digits[half..]),
            precision: half as u8,
        };
        if reference.in_band() {
            Ok(reference)
        } else {
            Err(refused())
        }
    }
}

impl TryFrom<String> for Mgrs {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Mgrs> for String {
    fn from(value: Mgrs) -> Self {
        value.to_string()
    }
}

impl fmt::Display for Mgrs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let width = usize::from(self.precision);
        write!(f, "{}{}{}{}", self.zone, self.band, self.column, self.row)?;
        if width > 0 {
            write!(f, "{:0width$}{:0width$}", self.easting, self.northing)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Mgrs;

    #[test]
    fn the_eiffel_tower_has_its_reference() {
        let mgrs = Mgrs::from_lon_lat(2.2945, 48.8582, 5).unwrap();
        assert_eq!(mgrs.to_string(), "31UDQ4825111932");
        let parsed: Mgrs = "31U DQ 48251 11932".parse().unwrap();
        assert_eq!(parsed, mgrs);
        let (lon, lat) = parsed.to_lon_lat().unwrap();
        assert!((lon - 2.2945).abs() < 1e-4 && (lat - 48.8582).abs() < 1e-4);
        assert_eq!(
            Mgrs::from_lon_lat(2.2945, 48.8582, 1).unwrap().to_string(),
            "31UDQ41"
        );
    }

    #[test]
    fn references_round_trip_across_the_globe() {
        for (lon, lat) in [
            (151.2153, -33.8568),
            (-74.0445, 40.6892),
            (18.4241, -33.9249),
            (-70.0, -79.0),
            (5.0, 60.0),
            (15.0, 78.0),
            (-179.9, 0.5),
            (0.1, -0.1),
            (-0.5, -79.9),
            (5.9, -72.1),
        ] {
            for precision in 0..5 {
                let coarse = Mgrs::from_lon_lat(lon, lat, precision).unwrap();
                assert!(coarse.to_string().parse::<Mgrs>().is_ok(), "{coarse}");
            }
            let mgrs = Mgrs::from_lon_lat(lon, lat, 5).unwrap();
            let again: Mgrs = mgrs.to_string().parse().unwrap();
            let (back_lon, back_lat) = again.to_lon_lat().unwrap();
            assert!(
                (back_lon - lon).abs() < 1e-4 && (back_lat - lat).abs() < 1e-4,
                "{mgrs} for {lon}, {lat} came back as {back_lon}, {back_lat}"
            );
        }
    }

    #[test]
    fn malformed_references_are_refused() {
        for bad in [
            "",
            "61UDQ",
            "31IDQ",
            "31USQ",
            "31UDQ123",
            "31UDQ12345678901",
            "U31DQ",
            // Row E is near 58°N in zone 31, north of band U (48°–56°).
            "31UDE",
        ] {
            assert!(bad.parse::<Mgrs>().is_err(), "{bad}");
        }
    }
}
