use crate::address::{hex, ipv4, mac};
use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// ARP and its obsolete reverse, RARP, which share one packet: hardware and
/// protocol types and lengths, an operation, and a sender and target address
/// of each kind. The lengths say how long the addresses are, so ARP over
/// Token Ring or for AppleTalk reads the same way.
pub struct Arp {
    reverse: bool,
}

impl Arp {
    /// The Address Resolution Protocol.
    pub const ARP: Self = Self { reverse: false };
    /// The Reverse Address Resolution Protocol.
    pub const RARP: Self = Self { reverse: true };
}

impl Dissector for Arp {
    fn protocol(&self) -> GrammarName {
        if self.reverse { "rarp" } else { "arp" }
            .parse()
            .expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("hardware_type", 0..2, unit.u16(0)?)?;
        let protocol = unit.u16(2)?;
        unit.field("protocol_type", 2..4, protocol)?;
        let hlen = usize::from(unit.u8(4)?);
        let plen = usize::from(unit.u8(5)?);
        unit.field("hardware_length", 4..5, hlen as u8)?;
        unit.field("protocol_length", 5..6, plen as u8)?;
        unit.field("operation", 6..8, unit.u16(6)?)?;
        let mut at = 8;
        for (name, len, is_hardware) in [
            ("sender_hardware", hlen, true),
            ("sender_protocol", plen, false),
            ("target_hardware", hlen, true),
            ("target_protocol", plen, false),
        ] {
            let bytes = unit.slice(at..at + len)?;
            let text = if is_hardware {
                mac(bytes)
            } else {
                // Dotted only for IPv4: AppleTalk's four bytes are not an IP address.
                match protocol {
                    0x0800 => ipv4(bytes).unwrap_or_else(|| hex(bytes)),
                    _ => hex(bytes),
                }
            };
            unit.field(name, at..at + len, text)?;
            at += len;
        }
        if at < unit.len() {
            unit.trailer("padding", at..unit.len(), 0u8)?;
        }
        Ok(Handoff::none())
    }
}
