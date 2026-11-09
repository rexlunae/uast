use crate::{Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// The Point-to-Point Protocol: an HDLC-like address and control byte, which
/// may be compressed away (and is absent inside PPPoE), then a protocol number of one byte or two (a
/// protocol number's first byte is even and its last odd, so a reader can tell).
pub struct Ppp;

impl Ppp {
    /// The protocol a PPP protocol number names, when one here does.
    fn protocol_of(number: u16) -> Option<&'static str> {
        Some(match number {
            0x0021 => "ipv4",
            0x0029 => "ddp",
            0x002B => "ipx",
            0x003F => "netbeui",
            0x0057 => "ipv6",
            0x0281 | 0x0283 => "mpls",
            _ => return None,
        })
    }

    /// Reads a protocol field at `at`, compressed or not, and hands on the rest.
    fn protocol_field(unit: &mut UnitWriter<'_>, at: usize) -> Result<Handoff, NetError> {
        let width = if unit.u8(at)? & 1 == 1 { 1 } else { 2 };
        let number = if width == 1 {
            u16::from(unit.u8(at)?)
        } else {
            unit.u16(at)?
        };
        unit.field("protocol", at..at + width, number)?;
        let rest = at + width..unit.len();
        Ok(match Self::protocol_of(number) {
            Some(name) => Handoff::to(rest, Demux::Grammar(name.parse().expect("listed"))),
            None => Handoff::opaque(rest, PayloadReason::Unknown),
        })
    }
}

impl Dissector for Ppp {
    fn protocol(&self) -> GrammarName {
        "ppp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut at = 0;
        if unit.slice(0..2).ok() == Some(&[0xFF, 0x03][..]) {
            unit.field("address", 0..1, 0xFFu8)?;
            unit.field("control", 1..2, 0x03u8)?;
            at = 2;
        }
        Self::protocol_field(unit, at)
    }
}
