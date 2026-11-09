//! The order a multi-byte value's bytes are stored in.

use serde::{Deserialize, Serialize};
use std::fmt;

/// The order of the bytes of a multi-byte value: least significant first, or most.
///
/// This is the order of one encoded value, so it has exactly two members. A machine
/// that can run in either order (MIPS, PowerPC, ARM) is *bi-endian*, which is a
/// property of the machine and is stated there as the list of orders it supports,
/// not as a third order here: any one program is still in one of the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ByteOrder {
    /// Least significant byte first: x86, RISC-V, most GPUs.
    Little,
    /// Most significant byte first, also called network order: SPARC, z/Architecture,
    /// m68k, and every Internet protocol header.
    Big,
}

impl ByteOrder {
    /// The order of the machine running this code.
    pub const NATIVE: Self = if cfg!(target_endian = "big") {
        Self::Big
    } else {
        Self::Little
    };

    /// The order the Internet protocols write their headers in.
    pub const NETWORK: Self = Self::Big;

    /// The spelling used in configs and attributes: `little` or `big`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Little => "little",
            Self::Big => "big",
        }
    }

    /// The order a name spells, the inverse of [`ByteOrder::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "little" => Some(Self::Little),
            "big" => Some(Self::Big),
            _ => None,
        }
    }

    /// Reads an unsigned 16-bit value in this order from the front of `bytes`, or
    /// `None` when there are fewer than two.
    pub fn read_u16(self, bytes: &[u8]) -> Option<u16> {
        let bytes: [u8; 2] = bytes.get(..2)?.try_into().ok()?;
        Some(match self {
            Self::Little => u16::from_le_bytes(bytes),
            Self::Big => u16::from_be_bytes(bytes),
        })
    }

    /// Reads an unsigned 32-bit value in this order from the front of `bytes`, or
    /// `None` when there are fewer than four.
    pub fn read_u32(self, bytes: &[u8]) -> Option<u32> {
        let bytes: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
        Some(match self {
            Self::Little => u32::from_le_bytes(bytes),
            Self::Big => u32::from_be_bytes(bytes),
        })
    }

    /// Reads an unsigned 64-bit value in this order from the front of `bytes`, or
    /// `None` when there are fewer than eight.
    pub fn read_u64(self, bytes: &[u8]) -> Option<u64> {
        let bytes: [u8; 8] = bytes.get(..8)?.try_into().ok()?;
        Some(match self {
            Self::Little => u64::from_le_bytes(bytes),
            Self::Big => u64::from_be_bytes(bytes),
        })
    }

    /// The bytes of a 16-bit value in this order.
    pub const fn write_u16(self, value: u16) -> [u8; 2] {
        match self {
            Self::Little => value.to_le_bytes(),
            Self::Big => value.to_be_bytes(),
        }
    }

    /// The bytes of a 32-bit value in this order.
    pub const fn write_u32(self, value: u32) -> [u8; 4] {
        match self {
            Self::Little => value.to_le_bytes(),
            Self::Big => value.to_be_bytes(),
        }
    }

    /// The bytes of a 64-bit value in this order.
    pub const fn write_u64(self, value: u64) -> [u8; 8] {
        match self {
            Self::Little => value.to_le_bytes(),
            Self::Big => value.to_be_bytes(),
        }
    }

    /// The other order.
    pub const fn swapped(self) -> Self {
        match self {
            Self::Little => Self::Big,
            Self::Big => Self::Little,
        }
    }

    /// Rewrites `bytes` in place, read as consecutive units of `unit` bytes in this
    /// order, into the order `to`. Nothing changes when the orders agree or the unit is
    /// one byte; a trailing partial unit is left as it is and its length returned, so a
    /// caller can tell a clean swap (`0`) from one that ran short.
    pub fn convert(self, to: Self, bytes: &mut [u8], unit: usize) -> usize {
        if self == to || unit <= 1 {
            return 0;
        }
        let mut chunks = bytes.chunks_exact_mut(unit);
        for chunk in &mut chunks {
            chunk.reverse();
        }
        chunks.into_remainder().len()
    }
}

impl fmt::Display for ByteOrder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::ByteOrder;

    #[test]
    fn values_read_in_the_order_named() {
        let bytes = [0x12, 0x34, 0x56, 0x78];
        assert_eq!(ByteOrder::Little.read_u32(&bytes), Some(0x7856_3412));
        assert_eq!(ByteOrder::Big.read_u32(&bytes), Some(0x1234_5678));
        assert_eq!(ByteOrder::Big.read_u16(&bytes), Some(0x1234));
        assert_eq!(
            ByteOrder::Little.read_u64(&[1, 0, 0, 0, 0, 0, 0, 0]),
            Some(1)
        );
        assert_eq!(ByteOrder::Big.read_u64(&bytes), None, "too short");
        assert_eq!(ByteOrder::NETWORK, ByteOrder::Big);
    }

    #[test]
    fn writes_invert_reads() {
        for order in [ByteOrder::Little, ByteOrder::Big] {
            assert_eq!(order.read_u16(&order.write_u16(0xBEEF)), Some(0xBEEF));
            assert_eq!(
                order.read_u32(&order.write_u32(0xDEAD_BEEF)),
                Some(0xDEAD_BEEF)
            );
            let value = 0x0123_4567_89AB_CDEF;
            assert_eq!(order.read_u64(&order.write_u64(value)), Some(value));
            assert_eq!(order.swapped().swapped(), order);
        }
        assert_eq!(ByteOrder::Big.write_u32(1), [0, 0, 0, 1]);
    }

    #[test]
    fn conversion_swaps_each_unit_and_reports_a_short_tail() {
        // Two big-endian MIPS instruction words become little-endian ones.
        let mut words = [0x24, 0x02, 0x00, 0x01, 0x03, 0xE0, 0x00, 0x08];
        assert_eq!(ByteOrder::Big.convert(ByteOrder::Little, &mut words, 4), 0);
        assert_eq!(words, [0x01, 0x00, 0x02, 0x24, 0x08, 0x00, 0xE0, 0x03]);
        let mut short = [1, 2, 3, 4, 5];
        assert_eq!(ByteOrder::Little.convert(ByteOrder::Big, &mut short, 2), 1);
        assert_eq!(short, [2, 1, 4, 3, 5]);
        let mut same = [1, 2];
        assert_eq!(ByteOrder::Big.convert(ByteOrder::Big, &mut same, 2), 0);
        assert_eq!(same, [1, 2]);
    }

    #[test]
    fn names_round_trip() {
        for order in [ByteOrder::Little, ByteOrder::Big] {
            assert_eq!(ByteOrder::from_name(order.name()), Some(order));
            assert_eq!(
                serde_json::to_string(&order).unwrap(),
                format!("\"{order}\"")
            );
        }
        assert_eq!(ByteOrder::from_name("bi"), None);
    }
}
