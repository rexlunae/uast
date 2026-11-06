//! The checksums a disk format uses, which are two different polynomials.

/// The CRC-32 the GUID table's header and entry array are checked with.
///
/// The format is the one every archive tool calls `crc32`: reflected, polynomial
/// `0xEDB88320`, seeded and finished with all ones. It is written out rather than
/// depended on because it is fifteen lines and the alternative is a dependency for
/// one loop.
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    checksum(bytes, 0xEDB8_8320)
}

/// The CRC-32**C** a VHDX header and region table are checked with.
///
/// A different polynomial from [`crc32`] — Castagnoli's `0x1EDC6F41`, which reflected
/// is `0x82F63B78` — and the difference is the whole point of naming it: the same bytes
/// give two unrelated numbers, so a reader that used the IEEE loop on a VHDX header
/// would report every header as corrupt. It has hardware support on most machines and
/// is used for storage and networking for exactly that reason.
pub(crate) fn crc32c(bytes: &[u8]) -> u32 {
    checksum(bytes, 0x82F6_3B78)
}

/// The CRC-32C register after `bytes`, from `crc`, with no seeding and no finishing.
///
/// ext4 chains its checksums this way: a filesystem seed from the UUID, then an inode's number
/// and generation, then the inode — each step continuing the register the last one left, and
/// the stored value is the register itself rather than its complement. The standard
/// [`crc32c`] of the same bytes is `!crc32c_update(!0, bytes)`.
pub(crate) fn crc32c_update(crc: u32, bytes: &[u8]) -> u32 {
    !update(!crc, bytes, 0x82F6_3B78)
}

/// A reflected CRC-32 with the given polynomial, as every table-free implementation is:
/// one bit at a time, the polynomial applied where the low bit is set.
fn checksum(bytes: &[u8], polynomial: u32) -> u32 {
    update(0, bytes, polynomial)
}

/// The finished checksum of `bytes` continuing from the finished checksum `previous`.
fn update(previous: u32, bytes: &[u8], polynomial: u32) -> u32 {
    let mut crc = !previous;

    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (polynomial & mask);
        }
    }

    !crc
}

#[cfg(test)]
mod tests {
    use super::{crc32, crc32c, crc32c_update};

    #[test]
    fn the_raw_register_is_the_complement_of_the_finished_checksum() {
        assert_eq!(crc32c_update(!0, b"123456789"), !0xE306_9283);
        // Chaining is the same as one pass over the concatenation.
        assert_eq!(
            crc32c_update(crc32c_update(!0, b"1234"), b"56789"),
            crc32c_update(!0, b"123456789")
        );
    }

    #[test]
    fn the_checksum_is_the_one_every_archive_tool_calls_crc32() {
        // The check values the CRC-32 specification states.
        assert_eq!(crc32(b""), 0x0000_0000);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(
            crc32(b"The quick brown fox jumps over the lazy dog"),
            0x414F_A339
        );
    }

    #[test]
    fn the_vhdx_checksum_is_the_published_crc32c_check_value() {
        // The check value the CRC-32C specification states, from the same nine bytes — which
        // is what makes the two functions distinguishable at all.
        assert_eq!(crc32c(b""), 0x0000_0000);
        assert_eq!(crc32c(b"123456789"), 0xE306_9283);
        assert_ne!(
            crc32c(b"123456789"),
            crc32(b"123456789"),
            "the polynomials are different, so the checksums are"
        );
        assert_eq!(crc32c(b"a"), 0xC1D0_4330);
    }

    #[test]
    fn a_single_changed_byte_changes_the_checksum() {
        let mut bytes = *b"EFI PART and the rest of a header";
        let ieee = crc32(&bytes);
        let castagnoli = crc32c(&bytes);
        bytes[0] ^= 1;

        assert_ne!(crc32(&bytes), ieee);
        assert_ne!(crc32c(&bytes), castagnoli);
    }
}
