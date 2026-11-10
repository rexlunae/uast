use std::net::IpAddr;

/// The addresses a transport's checksum covers, which the IP packet that
/// carries it holds, and how long IP says the transport's bytes are.
///
/// TCP, UDP, UDP-Lite, DCCP and ICMPv6 sum a pseudo-header of these with
/// their own bytes, so a reader that is handed them can check its checksum;
/// one that is not (a segment read alone) writes the checksum unchecked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// The sender's address.
    pub source: IpAddr,
    /// The receiver's address.
    pub destination: IpAddr,
    /// How many bytes IP says the payload is, which a capture may have cut.
    pub length: usize,
}

impl Endpoints {
    /// The pseudo-header for a payload of protocol `protocol` that is `length`
    /// bytes long: RFC 768's for IPv4, RFC 8200's for IPv6.
    pub fn pseudo_header(&self, protocol: u8, length: usize) -> Vec<u8> {
        let mut header = Vec::with_capacity(40);
        match (self.source, self.destination) {
            (IpAddr::V4(source), IpAddr::V4(destination)) => {
                header.extend(source.octets());
                header.extend(destination.octets());
                header.push(0);
                header.push(protocol);
                header.extend((length as u16).to_be_bytes());
            }
            (source, destination) => {
                header.extend(v6(source));
                header.extend(v6(destination));
                header.extend((length as u32).to_be_bytes());
                header.extend([0, 0, 0, protocol]);
            }
        }
        header
    }
}

fn v6(address: IpAddr) -> [u8; 16] {
    match address {
        IpAddr::V4(address) => address.to_ipv6_mapped().octets(),
        IpAddr::V6(address) => address.octets(),
    }
}
