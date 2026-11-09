use crate::{BitRange, Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// IEEE 802.2 Logical Link Control: a destination and a source service access
/// point, and a control field of one byte for unnumbered frames or two for
/// information and supervisory ones. The service access point says what the
/// payload is.
pub struct Llc;

impl Llc {
    /// The protocol a destination service access point names.
    fn protocol_of(sap: u8) -> Option<&'static str> {
        Some(match sap {
            0x06 => "ipv4",
            0x42 => "stp",
            0x98 => "arp",
            0xAA => "snap",
            0xE0 => "ipx",
            0xF0 => "netbeui",
            0xFE => "clnp",
            _ => return None,
        })
    }
}

impl Dissector for Llc {
    fn protocol(&self) -> GrammarName {
        "llc".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let dsap = unit.u8(0)?;
        unit.packed(
            "dsap",
            0..1,
            &[
                ("address", BitRange::new(0, 7).unwrap()),
                ("group", BitRange::new(7, 1).unwrap()),
            ],
        )?;
        unit.packed(
            "ssap",
            1..2,
            &[
                ("address", BitRange::new(0, 7).unwrap()),
                ("response", BitRange::new(7, 1).unwrap()),
            ],
        )?;
        // The low two bits of the first control byte are 11 for an unnumbered
        // frame, which has a one-byte control field.
        let control_len = if unit.u8(2)? & 0b11 == 0b11 { 1 } else { 2 };
        let control = unit.slice(2..2 + control_len)?;
        let value = control.iter().fold(0u16, |v, &b| (v << 8) | u16::from(b));
        unit.field("control", 2..2 + control_len, value)?;
        let start = 2 + control_len;
        // The OSI network layer's discriminator says which of its protocols
        // follows.
        let protocol = match (dsap & 0xFE, unit.u8(start).ok()) {
            (0xFE, Some(0x83)) => Some("isis"),
            (sap, _) => Self::protocol_of(sap),
        };
        Ok(match protocol {
            Some(name) => Handoff::to(
                start..unit.len(),
                Demux::Grammar(name.parse().expect("listed")),
            ),
            None => Handoff::opaque(start..unit.len(), PayloadReason::Unknown),
        })
    }
}
