//! A geohash: a cell of the globe named by interleaved bits in base 32.

use super::{Envelope, Position};
use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// The geohash alphabet: digits and lower-case letters without a, i, l and o.
const ALPHABET: &[u8; 32] = b"0123456789bcdefghjkmnpqrstuvwxyz";

/// A geohash cell, 1 to 12 characters. Each character adds five bits,
/// alternately halving longitude and latitude, longitude first, so a prefix is
/// the cell that contains it.
///
/// The text is kept lower-case; upper-case input is accepted.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Geohash(String);

impl Geohash {
    /// The longest geohash kept: 60 bits, finer than a centimetre.
    pub const MAX_LENGTH: usize = 12;

    /// The cell of the given length that contains a longitude and latitude.
    pub fn encode(longitude: f64, latitude: f64, length: usize) -> Option<Self> {
        if !(1..=Self::MAX_LENGTH).contains(&length)
            || !(-180.0..=180.0).contains(&longitude)
            || !(-90.0..=90.0).contains(&latitude)
        {
            return None;
        }
        let (mut lon, mut lat) = ((-180.0, 180.0), (-90.0, 90.0));
        let mut text = String::with_capacity(length);
        let mut even = true;
        for _ in 0..length {
            let mut index = 0;
            for _ in 0..5 {
                let (range, value) = if even {
                    (&mut lon, longitude)
                } else {
                    (&mut lat, latitude)
                };
                let middle = (range.0 + range.1) / 2.0;
                index <<= 1;
                if value >= middle {
                    index |= 1;
                    range.0 = middle;
                } else {
                    range.1 = middle;
                }
                even = !even;
            }
            text.push(char::from(ALPHABET[index]));
        }
        Some(Self(text))
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The cell as a longitude-latitude box.
    pub fn bounds(&self) -> Envelope {
        let (mut lon, mut lat) = ((-180.0, 180.0), (-90.0, 90.0));
        let mut even = true;
        for byte in self.0.bytes() {
            let index = ALPHABET
                .iter()
                .position(|&c| c == byte)
                .expect("checked when made");
            for bit in (0..5).rev() {
                let range = if even { &mut lon } else { &mut lat };
                let middle = (range.0 + range.1) / 2.0;
                if index >> bit & 1 == 1 {
                    range.0 = middle;
                } else {
                    range.1 = middle;
                }
                even = !even;
            }
        }
        Envelope::new(Position::xy(lon.0, lat.0), Position::xy(lon.1, lat.1))
            .expect("two-dimensional corners")
    }

    /// The cell one character shorter, unless this is a single character.
    pub fn parent(&self) -> Option<Self> {
        (self.0.len() > 1).then(|| Self(self.0[..self.0.len() - 1].to_string()))
    }
}

impl FromStr for Geohash {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let text = value.to_ascii_lowercase();
        if (1..=Self::MAX_LENGTH).contains(&text.len())
            && text.bytes().all(|b| ALPHABET.contains(&b))
        {
            Ok(Self(text))
        } else {
            Err(LanguageError(format!("{value:?} is not a geohash")))
        }
    }
}

impl TryFrom<String> for Geohash {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Geohash> for String {
    fn from(value: Geohash) -> Self {
        value.0
    }
}

impl fmt::Display for Geohash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::Geohash;

    #[test]
    fn the_wikipedia_example_round_trips() {
        // Jutland, from the geohash article: 57.64911, 10.40744 is u4pruydqqvj.
        let hash = Geohash::encode(10.40744, 57.64911, 11).unwrap();
        assert_eq!(hash.as_str(), "u4pruydqqvj");
        let bounds = hash.bounds();
        assert!(bounds.min.x.value() <= 10.40744 && 10.40744 <= bounds.max.x.value());
        assert!(bounds.min.y.value() <= 57.64911 && 57.64911 <= bounds.max.y.value());
        assert_eq!(hash.parent().unwrap().as_str(), "u4pruydqqv");
        assert_eq!("U4PRU".parse::<Geohash>().unwrap().as_str(), "u4pru");
        assert!("u4a".parse::<Geohash>().is_err());
        assert!("".parse::<Geohash>().is_err());
    }
}
