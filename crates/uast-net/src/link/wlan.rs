use crate::address::mac;
use crate::{BitRange, Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// The IEEE 802.11 MAC header, read to its payload: frame control, duration,
/// up to four addresses depending on the frame's type and direction, sequence
/// control, and the QoS and HT control fields of QoS data frames.
///
/// 802.11 is little-endian, unlike nearly everything else on a network, and
/// its frame-control bits are numbered from the least significant end; the
/// fields here are located the way every other wire field is, from the most
/// significant bit of the byte that holds them.
pub struct Wlan;

impl Dissector for Wlan {
    fn protocol(&self) -> GrammarName {
        "wlan".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, kind_byte) = unit.packed(
            "frame_kind",
            0..1,
            &[
                ("subtype", BitRange::new(0, 4).unwrap()),
                ("type", BitRange::new(4, 2).unwrap()),
                ("version", BitRange::new(6, 2).unwrap()),
            ],
        )?;
        let (_, flags) = unit.packed(
            "flags",
            1..2,
            &[
                ("order", BitRange::new(0, 1).unwrap()),
                ("protected", BitRange::new(1, 1).unwrap()),
                ("more_data", BitRange::new(2, 1).unwrap()),
                ("power_management", BitRange::new(3, 1).unwrap()),
                ("retry", BitRange::new(4, 1).unwrap()),
                ("more_fragments", BitRange::new(5, 1).unwrap()),
                ("from_ds", BitRange::new(6, 1).unwrap()),
                ("to_ds", BitRange::new(7, 1).unwrap()),
            ],
        )?;
        let subtype = kind_byte >> 4;
        let kind = (kind_byte >> 2) & 0b11;
        let protected = flags & 0x40 != 0;
        unit.field("duration", 2..4, unit.u16(2)?)?;
        unit.field("address1", 4..10, mac(unit.slice(4..10)?))?;
        if kind == 1 {
            // Control frames: an acknowledgement or clear-to-send has one address.
            let mut at = 10;
            if !matches!(subtype, 12 | 13) {
                unit.field("address2", 10..16, mac(unit.slice(10..16)?))?;
                at = 16;
            }
            return Ok(Handoff::opaque(at..unit.len(), PayloadReason::Data));
        }
        unit.field("address2", 10..16, mac(unit.slice(10..16)?))?;
        unit.field("address3", 16..22, mac(unit.slice(16..22)?))?;
        unit.packed(
            "sequence_control",
            22..24,
            &[
                ("sequence", BitRange::new(0, 12).unwrap()),
                ("fragment", BitRange::new(12, 4).unwrap()),
            ],
        )?;
        let mut at = 24;
        if kind == 2 && flags & 0b11 == 0b11 {
            unit.field("address4", 24..30, mac(unit.slice(24..30)?))?;
            at = 30;
        }
        let qos = kind == 2 && subtype & 0x8 != 0;
        let mut aggregate = false;
        if qos {
            let control = unit.u16(at)?;
            unit.field("qos_control", at..at + 2, control)?;
            // Bit 7: the body is an A-MSDU, subframes each with their own
            // addresses and length, not one LLC-headed MSDU.
            aggregate = control & 0x0080 != 0;
            at += 2;
            if flags & 0x80 != 0 {
                unit.field("ht_control", at..at + 4, unit.u32(at)?)?;
                at += 4;
            }
        }
        let rest = at..unit.len();
        Ok(if protected {
            Handoff::opaque(rest, PayloadReason::Encrypted)
        } else if aggregate {
            Handoff::opaque(rest, PayloadReason::Data)
        } else if kind == 2 && subtype & 0x4 == 0 {
            Handoff::to(rest, Demux::Grammar("llc".parse().expect("listed")))
        } else {
            Handoff::opaque(rest, PayloadReason::Data)
        })
    }
}
