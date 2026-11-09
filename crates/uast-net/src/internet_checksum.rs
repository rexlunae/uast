/// The Internet checksum (RFC 1071): the ones' complement of the ones'
/// complement sum of 16-bit big-endian words, over pieces read as one
/// sequence, so a pseudo-header and a segment can be summed without copying.
///
/// Over a header whose checksum field holds the sum, the result is zero; that
/// is how a received checksum is verified.
pub fn internet_checksum(pieces: &[&[u8]]) -> u16 {
    let mut sum: u32 = 0;
    let mut pending: Option<u8> = None;
    for piece in pieces {
        for &byte in *piece {
            match pending.take() {
                Some(high) => sum += u32::from(u16::from_be_bytes([high, byte])),
                None => pending = Some(byte),
            }
            if sum > 0xFFFF {
                sum = (sum & 0xFFFF) + (sum >> 16);
            }
        }
    }
    if let Some(high) = pending {
        sum += u32::from(u16::from_be_bytes([high, 0]));
    }
    while sum > 0xFFFF {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

#[cfg(test)]
mod tests {
    use super::internet_checksum;

    // The IPv4 header from the Wikipedia worked example, checksum 0xB861.
    const HEADER: [u8; 20] = [
        0x45, 0x00, 0x00, 0x73, 0x00, 0x00, 0x40, 0x00, 0x40, 0x11, 0xB8, 0x61, 0xC0, 0xA8, 0x00,
        0x01, 0xC0, 0xA8, 0x00, 0xC7,
    ];

    #[test]
    fn a_header_with_its_checksum_sums_to_zero() {
        assert_eq!(internet_checksum(&[&HEADER]), 0);
        let mut zeroed = HEADER;
        zeroed[10] = 0;
        zeroed[11] = 0;
        assert_eq!(internet_checksum(&[&zeroed]), 0xB861);
    }

    #[test]
    fn pieces_sum_as_one_sequence_even_across_odd_boundaries() {
        let mut zeroed = HEADER;
        zeroed[10] = 0;
        zeroed[11] = 0;
        let (a, b) = zeroed.split_at(7);
        assert_eq!(internet_checksum(&[a, b]), 0xB861);
        // RFC 1071's odd-length rule pads the last byte with zero.
        assert_eq!(internet_checksum(&[&[0x01]]), !0x0100);
    }
}
