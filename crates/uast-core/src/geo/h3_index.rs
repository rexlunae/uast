//! An H3 cell index.

use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// The base cells that are pentagons: their first non-zero digit is never 1.
const PENTAGONS: [u8; 12] = [4, 14, 24, 38, 49, 58, 63, 72, 83, 97, 107, 117];

/// An H3 cell, as its 64-bit index: a mode of 1, a resolution from 0 to 15, a
/// base cell from 0 to 121, and one 3-bit digit (0 to 6) per resolution, with
/// the unused digits all 7. Written as lower-case hex: `8928308280fffff`.
///
/// This is the index's structure — resolution, base cell, digits, parent and
/// centre child — not the icosahedral projection that maps a cell to the
/// globe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct H3Index(u64);

impl H3Index {
    /// An index, when it is a well-formed cell.
    pub fn new(index: u64) -> Option<Self> {
        let candidate = Self(index);
        let mode = (index >> 59) & 0xF;
        let reserved = (index >> 56) & 0x7;
        let high = index >> 63;
        let resolution = candidate.resolution();
        let base = candidate.base_cell();
        if high != 0 || mode != 1 || reserved != 0 || base > 121 {
            return None;
        }
        let digits: Vec<u8> = (1..=15).map(|r| candidate.digit(r).unwrap_or(7)).collect();
        let used_ok = digits[..usize::from(resolution)].iter().all(|&d| d < 7);
        let unused_ok = digits[usize::from(resolution)..].iter().all(|&d| d == 7);
        let pentagon_ok = !PENTAGONS.contains(&base)
            || digits[..usize::from(resolution)]
                .iter()
                .find(|&&d| d != 0)
                .is_none_or(|&d| d != 1);
        (used_ok && unused_ok && pentagon_ok).then_some(candidate)
    }

    /// The 64 bits.
    pub const fn bits(self) -> u64 {
        self.0
    }

    /// The resolution, 0 (122 base cells) to 15 (about a square metre).
    pub const fn resolution(self) -> u8 {
        ((self.0 >> 52) & 0xF) as u8
    }

    /// The base cell, 0 to 121.
    pub const fn base_cell(self) -> u8 {
        ((self.0 >> 45) & 0x7F) as u8
    }

    /// The digit at a resolution from 1 to 15: 0 to 6, or 7 when unused.
    /// Resolutions outside 1 to 15 have no digit.
    pub const fn digit(self, resolution: u8) -> Option<u8> {
        if resolution == 0 || resolution > 15 {
            return None;
        }
        Some(((self.0 >> ((15 - resolution as u64) * 3)) & 0x7) as u8)
    }

    /// Whether the cell is one of the twelve pentagons at its resolution.
    pub fn is_pentagon(self) -> bool {
        PENTAGONS.contains(&self.base_cell())
            && (1..=self.resolution()).all(|r| self.digit(r) == Some(0))
    }

    /// The cell that contains this one at a coarser resolution.
    pub fn parent(self, resolution: u8) -> Option<Self> {
        if resolution > self.resolution() {
            return None;
        }
        let mut bits = (self.0 & !(0xF << 52)) | (u64::from(resolution) << 52);
        for r in resolution + 1..=15 {
            bits |= 0x7 << ((15 - u64::from(r)) * 3);
        }
        Some(Self(bits))
    }

    /// The child at the centre of this cell, at a finer resolution.
    pub fn center_child(self, resolution: u8) -> Option<Self> {
        if resolution < self.resolution() || resolution > 15 {
            return None;
        }
        let mut bits = (self.0 & !(0xF << 52)) | (u64::from(resolution) << 52);
        for r in self.resolution() + 1..=resolution {
            bits &= !(0x7 << ((15 - u64::from(r)) * 3));
        }
        Some(Self(bits))
    }
}

impl FromStr for H3Index {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let text = value.trim();
        text.bytes()
            .all(|b| b.is_ascii_hexdigit())
            .then(|| u64::from_str_radix(text, 16).ok())
            .flatten()
            .and_then(Self::new)
            .ok_or_else(|| LanguageError(format!("{value:?} is not an H3 cell")))
    }
}

impl TryFrom<String> for H3Index {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<H3Index> for String {
    fn from(value: H3Index) -> Self {
        value.to_string()
    }
}

impl fmt::Display for H3Index {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:x}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::H3Index;

    #[test]
    fn the_documentation_cell_reads() {
        // The cell the H3 documentation uses throughout, in San Francisco.
        let cell: H3Index = "8928308280fffff".parse().unwrap();
        assert_eq!(cell.resolution(), 9);
        assert_eq!(cell.base_cell(), 20);
        assert!(!cell.is_pentagon());
        assert_eq!(cell.to_string(), "8928308280fffff");

        let parent = cell.parent(5).unwrap();
        assert_eq!(parent.resolution(), 5);
        assert_eq!(parent.to_string(), "85283083fffffff");
        assert_eq!(parent.center_child(9).unwrap().resolution(), 9);
        assert_eq!(cell.parent(10), None);
    }

    #[test]
    fn malformed_indexes_are_refused() {
        // Mode 2 is a directed edge, not a cell.
        assert!("1128308280fffff".parse::<H3Index>().is_err());
        // A sign is not a hex digit.
        assert!("+8928308280fffff".parse::<H3Index>().is_err());
        assert_eq!(
            "8928308280fffff".parse::<H3Index>().unwrap().digit(16),
            None
        );
        // A used digit of 7.
        assert!("8928308287fffff".parse::<H3Index>().is_err());
        // An unused digit that is not 7.
        assert!("8928308280ffff0".parse::<H3Index>().is_err());
        // A pentagon (base cell 4) whose first non-zero digit is 1.
        let pentagon = (1u64 << 59) | (1 << 52) | (4 << 45) | (1 << 42) | ((1 << 42) - 1);
        assert_eq!(H3Index::new(pentagon), None);
        let pentagon_center = (1u64 << 59) | (4 << 45) | ((1 << 45) - 1);
        assert!(H3Index::new(pentagon_center).unwrap().is_pentagon());
    }
}
