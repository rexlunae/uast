use crate::address::hex;
use crate::{BitRange, Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// The Spanning Tree Protocol's bridge protocol data units: a topology change
/// notice of four bytes, or a configuration BPDU naming the root bridge, the
/// path cost to it and the sender — with one more byte in Rapid STP and its
/// multiple-instance extension after that.
pub struct Stp;

impl Dissector for Stp {
    fn protocol(&self) -> GrammarName {
        "stp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("protocol_id", 0..2, unit.u16(0)?)?;
        let version = unit.u8(2)?;
        unit.field("version", 2..3, version)?;
        let kind = unit.u8(3)?;
        unit.field("bpdu_type", 3..4, kind)?;
        let mut at = 4;
        if kind != 0x80 {
            unit.packed(
                "flags",
                4..5,
                &[
                    ("topology_change_ack", BitRange::new(0, 1).unwrap()),
                    ("agreement", BitRange::new(1, 1).unwrap()),
                    ("forwarding", BitRange::new(2, 1).unwrap()),
                    ("learning", BitRange::new(3, 1).unwrap()),
                    ("port_role", BitRange::new(4, 2).unwrap()),
                    ("proposal", BitRange::new(6, 1).unwrap()),
                    ("topology_change", BitRange::new(7, 1).unwrap()),
                ],
            )?;
            unit.field("root_id", 5..13, hex(unit.slice(5..13)?))?;
            unit.field("root_path_cost", 13..17, unit.u32(13)?)?;
            unit.field("bridge_id", 17..25, hex(unit.slice(17..25)?))?;
            unit.field("port_id", 25..27, unit.u16(25)?)?;
            for (name, offset) in [
                ("message_age", 27),
                ("max_age", 29),
                ("hello_time", 31),
                ("forward_delay", 33),
            ] {
                // Times are in 1/256ths of a second.
                unit.field(name, offset..offset + 2, unit.u16(offset)?)?;
            }
            at = 35;
            if version >= 2 && at < unit.len() {
                unit.field("version1_length", 35..36, unit.u8(35)?)?;
                at = 36;
            }
        }
        if at < unit.len() {
            let name = if version >= 3 { "mstp" } else { "padding" };
            unit.trailer(name, at..unit.len(), hex(unit.slice(at..unit.len())?))?;
        }
        Ok(Handoff::none())
    }
}
