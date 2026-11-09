use super::rip_version::RipVersion;
use crate::address::{hex, ipv4, ipv6};
use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// RIP versions 1 and 2 (RFC 2453) and RIPng (RFC 2080): a command, a
/// version and two zero bytes, then twenty-byte route entries, as options.
/// A RIP entry is an address family, a route tag, an address, a mask, a next
/// hop and a metric (version 1 leaves the tag, mask and next hop zero), and
/// an entry of family 0xFFFF is authentication. A RIPng entry is a prefix,
/// a route tag, a prefix length and a metric.
pub struct Rip {
    version: RipVersion,
}

impl Rip {
    /// RIP and RIPng.
    pub fn all() -> [Self; 2] {
        [RipVersion::Rip, RipVersion::Ripng].map(|version| Self { version })
    }
}

impl Dissector for Rip {
    fn protocol(&self) -> GrammarName {
        self.version.name()
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let command = unit.u8(0)?;
        if !(1..=2).contains(&command) {
            return Err(NetError::Malformed(format!("RIP command {command}")));
        }
        unit.field("command", 0..1, command)?;
        unit.field("version", 1..2, unit.u8(1)?)?;
        unit.field("zero", 2..4, unit.u16(2)?)?;
        if !(unit.len() - 4).is_multiple_of(20) {
            return Err(NetError::Malformed(format!(
                "{} bytes of entries is not a whole number of them",
                unit.len() - 4
            )));
        }
        for at in (4..unit.len()).step_by(20) {
            let fields = if self.version == RipVersion::Ripng {
                let prefix = ipv6(unit.slice(at..at + 16)?).expect("16 bytes");
                vec![
                    unit.make_field("prefix", at..at + 16, prefix)?,
                    unit.make_field("route_tag", at + 16..at + 18, unit.u16(at + 16)?)?,
                    unit.make_field("prefix_length", at + 18..at + 19, unit.u8(at + 18)?)?,
                    unit.make_field("metric", at + 19..at + 20, unit.u8(at + 19)?)?,
                ]
            } else if unit.u16(at)? == 0xFFFF {
                vec![
                    unit.make_field("family", at..at + 2, 0xFFFFu16)?,
                    unit.make_field("auth_type", at + 2..at + 4, unit.u16(at + 2)?)?,
                    unit.make_field(
                        "auth_data",
                        at + 4..at + 20,
                        hex(unit.slice(at + 4..at + 20)?),
                    )?,
                ]
            } else {
                let address = |unit: &UnitWriter<'_>, start: usize| -> Result<String, NetError> {
                    Ok(ipv4(unit.slice(start..start + 4)?).expect("4 bytes"))
                };
                vec![
                    unit.make_field("family", at..at + 2, unit.u16(at)?)?,
                    unit.make_field("route_tag", at + 2..at + 4, unit.u16(at + 2)?)?,
                    unit.make_field("address", at + 4..at + 8, address(unit, at + 4)?)?,
                    unit.make_field("mask", at + 8..at + 12, address(unit, at + 8)?)?,
                    unit.make_field("next_hop", at + 12..at + 16, address(unit, at + 12)?)?,
                    unit.make_field("metric", at + 16..at + 20, unit.u32(at + 16)?)?,
                ]
            };
            unit.option("entry", at..at + 20, &fields)?;
        }
        Ok(Handoff::none())
    }
}
