//! An Open Location Code ("plus code").

use super::{Envelope, Position};
use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// The 20 digits, chosen to avoid spelling words.
const ALPHABET: &[u8; 20] = b"23456789CFGHJMPQRVWX";
/// Where the `+` goes in a full code.
const SEPARATOR_AT: usize = 8;
/// The most digits a code carries.
const MAX_DIGITS: usize = 15;
/// Pair digits per degree at the finest pair level, and the grid's divisions.
const PAIR_LENGTH: usize = 10;
const GRID_ROWS: u64 = 5;
const GRID_COLUMNS: u64 = 4;
const GRID_DIGITS: u32 = 5;
/// Units per degree of the finest code this type writes: 8000 pair units,
/// then five grid divisions.
const LATITUDE_UNITS: f64 = 8000.0 * 3125.0;
const LONGITUDE_UNITS: f64 = 8000.0 * 1024.0;

/// A full Open Location Code: `849VCWC8+R9`, an area named by pairs of base-20
/// latitude and longitude digits, then grid digits that divide a cell 5 by 4.
///
/// A short code (`CWC8+R9`, which needs a nearby place to recover) and padded
/// codes (`7FG40000+`) parse too; [`PlusCode::is_full`] says which.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PlusCode(String);

impl PlusCode {
    /// The code of a given number of digits for a latitude and longitude:
    /// 2, 4, 6 or 8 (padded), or 10 to 15.
    pub fn encode(latitude: f64, longitude: f64, digits: usize) -> Option<Self> {
        if !(digits >= 2
            && (digits >= PAIR_LENGTH || digits.is_multiple_of(2))
            && digits <= MAX_DIGITS)
            || !latitude.is_finite()
            || !longitude.is_finite()
        {
            return None;
        }
        let latitude = latitude.clamp(-90.0, 90.0);
        let longitude = (longitude + 180.0).rem_euclid(360.0) - 180.0;
        let units =
            |value: f64, per_degree: f64| ((value * per_degree * 1e6).round() / 1e6).floor() as i64;
        let mut lat = units(latitude + 90.0, LATITUDE_UNITS);
        let mut lng = units(longitude + 180.0, LONGITUDE_UNITS);
        // The north pole is in the cell below it.
        lat = lat.min((180.0 * LATITUDE_UNITS) as i64 - 1);

        let mut code = Vec::with_capacity(16);
        if digits > PAIR_LENGTH {
            for _ in 0..GRID_DIGITS {
                let row = lat as u64 % GRID_ROWS;
                let column = lng as u64 % GRID_COLUMNS;
                code.push(ALPHABET[(row * GRID_COLUMNS + column) as usize]);
                lat /= GRID_ROWS as i64;
                lng /= GRID_COLUMNS as i64;
            }
        } else {
            lat /= GRID_ROWS.pow(GRID_DIGITS) as i64;
            lng /= GRID_COLUMNS.pow(GRID_DIGITS) as i64;
        }
        for _ in 0..PAIR_LENGTH / 2 {
            code.push(ALPHABET[(lng % 20) as usize]);
            code.push(ALPHABET[(lat % 20) as usize]);
            lat /= 20;
            lng /= 20;
        }
        code.reverse();
        // The grid digits were pushed finest first; reversing put them last,
        // coarsest first, as the code writes them.
        let mut text: String = code.iter().map(|&b| char::from(b)).collect();
        text.truncate(digits);
        while text.len() < SEPARATOR_AT {
            text.push('0');
        }
        text.insert(SEPARATOR_AT, '+');
        Some(Self(text))
    }

    /// The text, upper-case.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this is a full code, which names an area by itself.
    pub fn is_full(&self) -> bool {
        self.0.find('+') == Some(SEPARATOR_AT)
    }

    /// The area a full code names, as a longitude-latitude box.
    pub fn bounds(&self) -> Option<Envelope> {
        if !self.is_full() {
            return None;
        }
        let digits: Vec<u64> = self
            .0
            .bytes()
            .filter(|&b| b != b'+' && b != b'0')
            .map(|b| ALPHABET.iter().position(|&c| c == b).expect("checked") as u64)
            .collect();
        let (mut south, mut west) = (-90.0, -180.0);
        let mut size = 20.0;
        let (mut lat_size, mut lng_size) = (20.0, 20.0);
        for pair in digits.chunks(2).take(PAIR_LENGTH / 2) {
            south += pair[0] as f64 * size;
            if let Some(&lng) = pair.get(1) {
                west += lng as f64 * size;
            }
            lat_size = size;
            lng_size = size;
            size /= 20.0;
        }
        for &digit in digits.iter().skip(PAIR_LENGTH) {
            lat_size /= GRID_ROWS as f64;
            lng_size /= GRID_COLUMNS as f64;
            south += (digit / GRID_COLUMNS) as f64 * lat_size;
            west += (digit % GRID_COLUMNS) as f64 * lng_size;
        }
        Envelope::new(
            Position::xy(west, south),
            Position::xy(west + lng_size, (south + lat_size).min(90.0)),
        )
    }
}

impl FromStr for PlusCode {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let refused = || LanguageError(format!("{value:?} is not an Open Location Code"));
        let text = value.trim().to_ascii_uppercase();
        let separator = text.find('+').ok_or_else(refused)?;
        let (before, after) = (&text[..separator], &text[separator + 1..]);
        let valid = |part: &str| part.bytes().all(|b| ALPHABET.contains(&b));
        let padding = before.find('0');
        let well_formed = separator > 0
            && separator <= SEPARATOR_AT
            && separator % 2 == 0
            && !after.contains('+')
            && after.len() != 1
            && after.len() <= MAX_DIGITS - SEPARATOR_AT
            && valid(after)
            && match padding {
                // Padding fills whole pairs to the separator, in a full code
                // with nothing after it.
                Some(at) => {
                    separator == SEPARATOR_AT
                        && at % 2 == 0
                        && at > 0
                        && before[at..].bytes().all(|b| b == b'0')
                        && valid(&before[..at])
                        && after.is_empty()
                }
                None => valid(before) && !before.is_empty(),
            };
        if !well_formed {
            return Err(refused());
        }
        // The first latitude digit is at most 8 (90°), the first longitude
        // digit at most 17 (180°).
        if separator == SEPARATOR_AT {
            let first = |i: usize| ALPHABET.iter().position(|&c| c == text.as_bytes()[i]);
            if first(0).is_some_and(|d| d > 8) || first(1).is_some_and(|d| d > 17) {
                return Err(refused());
            }
        }
        Ok(Self(text))
    }
}

impl TryFrom<String> for PlusCode {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<PlusCode> for String {
    fn from(value: PlusCode) -> Self {
        value.0
    }
}

impl fmt::Display for PlusCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::PlusCode;

    #[test]
    fn the_reference_vectors_encode() {
        // From the reference implementation's encoding tests.
        let cases = [
            (20.375, 2.775, 6, "7FG49Q00+"),
            (20.3700625, 2.7821875, 10, "7FG49QCJ+2V"),
            (20.3701125, 2.782234375, 11, "7FG49QCJ+2VX"),
            (47.0000625, 8.0000625, 10, "8FVC2222+22"),
            (-41.2730625, 174.7859375, 10, "4VCPPQGP+Q9"),
        ];
        for (lat, lng, digits, expected) in cases {
            let code = PlusCode::encode(lat, lng, digits).unwrap();
            assert_eq!(code.as_str(), expected, "{lat}, {lng}");
            let bounds = code.bounds().unwrap();
            assert!(bounds.min.y.value() <= lat && lat < bounds.max.y.value());
            assert!(bounds.min.x.value() <= lng && lng < bounds.max.x.value());
        }
    }

    #[test]
    fn a_code_decodes_to_its_area() {
        let bounds = "7FG49QCJ+2V".parse::<PlusCode>().unwrap().bounds().unwrap();
        assert!((bounds.min.y.value() - 20.37).abs() < 1e-9);
        assert!((bounds.min.x.value() - 2.782125).abs() < 1e-9);
        assert!((bounds.max.y.value() - bounds.min.y.value() - 0.000125).abs() < 1e-12);
    }

    #[test]
    fn malformed_codes_are_refused() {
        for bad in [
            "7FG49QCJ2V",
            "7FG49Q0+",
            "7FG40Q00+",
            "7FG4+0000",
            "WFG49QCJ+2V",
            "7FG49QCJ+2",
            "+22",
            "7FG49QCJ+2VXXXXXX",
        ] {
            assert!(bad.parse::<PlusCode>().is_err(), "{bad}");
        }
        let short: PlusCode = "CJ+2V".parse().unwrap();
        assert!(!short.is_full());
        assert_eq!(short.bounds(), None);
        assert!("7fg49qcj+2v".parse::<PlusCode>().unwrap().is_full());
        assert_eq!(PlusCode::encode(0.0, f64::INFINITY, 10), None);
        assert_eq!(PlusCode::encode(f64::NAN, 0.0, 10), None);
    }
}
