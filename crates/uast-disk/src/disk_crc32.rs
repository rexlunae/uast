//! The checksum a GUID table and a VHD footer both use.

/// The CRC-32 the GUID table's header and entry array are checked with.
///
/// The format is the one every archive tool calls `crc32`: reflected, polynomial
/// `0xEDB88320`, seeded and finished with all ones. It is written out rather than
/// depended on because it is fifteen lines and the alternative is a dependency for
/// one loop.
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;

    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }

    !crc
}

#[cfg(test)]
mod tests {
    use super::crc32;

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
    fn a_single_changed_byte_changes_the_checksum() {
        let mut bytes = *b"EFI PART and the rest of a header";
        let before = crc32(&bytes);
        bytes[0] ^= 1;

        assert_ne!(crc32(&bytes), before);
    }
}
