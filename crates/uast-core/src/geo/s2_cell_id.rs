//! An S2 cell id.

use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// An S2 cell, as its 64-bit id: three bits of cube face (0 to 5), then the
/// cell's position along the face's Hilbert curve, two bits per level, ended by
/// a single 1 bit whose place gives the level (0 to 30). Written as a token:
/// the hex with its trailing zeros removed, `89c25`.
///
/// This is the id's structure — face, level, parent, children's range — not the
/// projection from a latitude and longitude onto the cube.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct S2CellId(u64);

impl S2CellId {
    /// The finest level.
    pub const MAX_LEVEL: u8 = 30;

    /// An id, when it is a well-formed cell.
    pub fn new(id: u64) -> Option<Self> {
        (id != 0 && id >> 61 < 6 && id.trailing_zeros().is_multiple_of(2)).then_some(Self(id))
    }

    /// The face-level cell for a face from 0 to 5.
    pub fn face_cell(face: u8) -> Option<Self> {
        (face < 6).then(|| Self((u64::from(face) << 61) | (1 << 60)))
    }

    /// The 64 bits.
    pub const fn bits(self) -> u64 {
        self.0
    }

    /// The cube face, 0 to 5.
    pub const fn face(self) -> u8 {
        (self.0 >> 61) as u8
    }

    /// The level, 0 (a whole face) to 30 (about a square centimetre).
    pub const fn level(self) -> u8 {
        Self::MAX_LEVEL - (self.0.trailing_zeros() / 2) as u8
    }

    /// The lowest set bit, which marks the level.
    const fn lowest_bit(self) -> u64 {
        self.0 & self.0.wrapping_neg()
    }

    /// The cell that contains this one at a coarser level.
    pub fn parent(self, level: u8) -> Option<Self> {
        if level > self.level() {
            return None;
        }
        let bit = 1u64 << (2 * u32::from(Self::MAX_LEVEL - level));
        Some(Self((self.0 & bit.wrapping_neg()) | bit))
    }

    /// The first and last leaf ids inside this cell, which bound every
    /// descendant: a cell contains another when its range holds the other's id.
    pub const fn range(self) -> (u64, u64) {
        let lowest = self.lowest_bit();
        (self.0 - (lowest - 1), self.0 + (lowest - 1))
    }

    /// Whether this cell contains another (or is it).
    pub const fn contains(self, other: Self) -> bool {
        let (min, max) = self.range();
        min <= other.0 && other.0 <= max
    }
}

impl FromStr for S2CellId {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let token = value.trim();
        let refused = || LanguageError(format!("{value:?} is not an S2 cell token"));
        if token.is_empty() || token.len() > 16 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(refused());
        }
        let padded = format!("{token:0<16}");
        u64::from_str_radix(&padded, 16)
            .ok()
            .and_then(Self::new)
            .ok_or_else(refused)
    }
}

impl TryFrom<String> for S2CellId {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<S2CellId> for String {
    fn from(value: S2CellId) -> Self {
        value.to_string()
    }
}

impl fmt::Display for S2CellId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hex = format!("{:016x}", self.0);
        f.write_str(hex.trim_end_matches('0'))
    }
}

#[cfg(test)]
mod tests {
    use super::S2CellId;

    #[test]
    fn a_token_reads_as_its_cell() {
        // Face 4 (around New York): 89c25 ends in binary 0101, its marking bit
        // at bit 44, so level 30 - 44 / 2 = 8.
        let cell: S2CellId = "89c25".parse().unwrap();
        assert_eq!(cell.face(), 4);
        assert_eq!(cell.level(), 8);
        assert_eq!(cell.to_string(), "89c25");

        let parent = cell.parent(4).unwrap();
        assert_eq!(parent.level(), 4);
        assert!(parent.contains(cell));
        assert!(!cell.contains(parent));
        assert_eq!(cell.parent(4).unwrap().parent(0), S2CellId::face_cell(4));
        assert_eq!(cell.parent(10), None);
    }

    #[test]
    fn malformed_ids_are_refused() {
        assert!("X".parse::<S2CellId>().is_err());
        assert!("+89c25".parse::<S2CellId>().is_err());
        // Face 7 does not exist.
        assert!("f".parse::<S2CellId>().is_err());
        // The marking bit at an odd place.
        assert_eq!(S2CellId::new(0b1000), None);
        assert_eq!(S2CellId::new(0), None);
    }
}
