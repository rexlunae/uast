use crate::address::mac;
use crate::{Demux, Dissector, EtherType, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// Linux "cooked" capture, versions 1 and 2: what Linux records when it
/// captures on every interface at once and cannot keep each one's own link
/// header. Version 2 adds the interface index and reorders the fields.
pub struct Sll;

impl Sll {
    fn handoff(protocol: u16, start: usize, len: usize) -> Handoff {
        let rest = start..len;
        match protocol {
            // Novell raw 802.3 and 802.2 LLC frames have no EtherType of their own.
            0x0001 => Handoff::to(rest, Demux::Grammar("ipx".parse().expect("listed"))),
            0x0004 => Handoff::to(rest, Demux::Grammar("llc".parse().expect("listed"))),
            value if !EtherType(value).is_length() => {
                Handoff::to(rest, Demux::EtherType(EtherType(value)))
            }
            _ => Handoff::opaque(rest, PayloadReason::Unknown),
        }
    }
}

impl Dissector for Sll {
    fn protocol(&self) -> GrammarName {
        "sll".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        // The link type names the version. Handed none, a reader tells them
        // apart by the first field: version 1's is a packet type, at most 4,
        // and version 2's is a protocol, normally an EtherType.
        let first = unit.u16(0)?;
        let second = match unit.version().map(|version| version.as_str()) {
            Some("2") => true,
            Some(_) => false,
            None => first > 4,
        };
        if second {
            unit.field("protocol", 0..2, first)?;
            unit.field("reserved", 2..4, unit.u16(2)?)?;
            unit.field("interface_index", 4..8, unit.u32(4)?)?;
            unit.field("hardware_type", 8..10, unit.u16(8)?)?;
            unit.field("packet_type", 10..11, unit.u8(10)?)?;
            let len = usize::from(unit.u8(11)?).min(8);
            unit.field("address_length", 11..12, unit.u8(11)?)?;
            unit.field("address", 12..20, mac(&unit.slice(12..20)?[..len]))?;
            return Ok(Self::handoff(first, 20, unit.len()));
        }
        unit.field("packet_type", 0..2, first)?;
        unit.field("hardware_type", 2..4, unit.u16(2)?)?;
        let len = usize::from(unit.u16(4)?).min(8);
        unit.field("address_length", 4..6, unit.u16(4)?)?;
        unit.field("address", 6..14, mac(&unit.slice(6..14)?[..len]))?;
        let protocol = unit.u16(14)?;
        unit.field("protocol", 14..16, protocol)?;
        Ok(Self::handoff(protocol, 16, unit.len()))
    }
}
