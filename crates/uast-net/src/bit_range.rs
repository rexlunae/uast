use serde::{Deserialize, Serialize};

/// Where a field narrower than its bytes lives: `bits` bits starting `offset`
/// bits after the most significant bit of the value the bytes that hold it
/// read as, in their unit's byte order.
///
/// Protocol diagrams number bits from the most significant end, so IPv4's
/// version is `BitRange { offset: 0, bits: 4 }` of byte 0 and its fragment
/// offset is `BitRange { offset: 3, bits: 13 }` of bytes 6–7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BitRange {
    /// Bits from the most significant bit of the holding bytes.
    pub offset: u32,
    /// How many bits the field has.
    pub bits: u32,
}

impl BitRange {
    /// A range, when it is not empty.
    pub const fn new(offset: u32, bits: u32) -> Option<Self> {
        if bits == 0 {
            None
        } else {
            Some(Self { offset, bits })
        }
    }

    /// The field's value in a big-endian word of `width` bits that holds it,
    /// or `None` when the range does not fit in the word.
    pub const fn extract(self, word: u64, width: u32) -> Option<u64> {
        if width > 64 || self.bits > 64 || self.offset + self.bits > width {
            return None;
        }
        let shift = width - self.offset - self.bits;
        let mask = if self.bits == 64 {
            u64::MAX
        } else {
            (1u64 << self.bits) - 1
        };
        Some((word >> shift) & mask)
    }
}

#[cfg(test)]
mod tests {
    use super::BitRange;

    #[test]
    fn fields_are_numbered_from_the_most_significant_bit() {
        // IPv4 byte 0 of 0x45: version 4, header length 5 words.
        assert_eq!(BitRange::new(0, 4).unwrap().extract(0x45, 8), Some(4));
        assert_eq!(BitRange::new(4, 4).unwrap().extract(0x45, 8), Some(5));
        // Flags and fragment offset of 0x4000: don't fragment, offset 0.
        assert_eq!(BitRange::new(1, 1).unwrap().extract(0x4000, 16), Some(1));
        assert_eq!(BitRange::new(3, 13).unwrap().extract(0x4000, 16), Some(0));
        assert_eq!(
            BitRange::new(0, 64).unwrap().extract(u64::MAX, 64),
            Some(u64::MAX)
        );
        assert_eq!(BitRange::new(6, 4).unwrap().extract(0, 8), None);
        assert_eq!(BitRange::new(0, 0), None);
    }
}
