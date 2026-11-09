//! The canonical spellings of the addresses fields hold.

use std::net::{Ipv4Addr, Ipv6Addr};

/// A 48-bit MAC address, `00:1b:21:3a:4f:5c`; other lengths as colon hex too.
pub fn mac(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// An IPv4 address, `192.0.2.1`; `None` unless four bytes.
pub fn ipv4(bytes: &[u8]) -> Option<String> {
    let octets: [u8; 4] = bytes.try_into().ok()?;
    Some(Ipv4Addr::from(octets).to_string())
}

/// An IPv6 address in RFC 5952 form, `2001:db8::1`; `None` unless sixteen bytes.
pub fn ipv6(bytes: &[u8]) -> Option<String> {
    let octets: [u8; 16] = bytes.try_into().ok()?;
    Some(Ipv6Addr::from(octets).to_string())
}

/// Bytes as lower-case hexadecimal with no separators.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn addresses_are_spelled_canonically() {
        assert_eq!(
            super::mac(&[0, 0x1b, 0x21, 0x3a, 0x4f, 0x5c]),
            "00:1b:21:3a:4f:5c"
        );
        assert_eq!(super::ipv4(&[192, 0, 2, 1]).unwrap(), "192.0.2.1");
        let mut v6 = [0u8; 16];
        v6[0] = 0x20;
        v6[1] = 0x01;
        v6[2] = 0x0d;
        v6[3] = 0xb8;
        v6[15] = 1;
        assert_eq!(super::ipv6(&v6).unwrap(), "2001:db8::1");
        assert_eq!(super::ipv4(&[1, 2, 3]), None);
        assert_eq!(super::hex(&[0xde, 0xad]), "dead");
    }
}
