use super::bits;
use crate::address::hex;
use crate::{Demux, Dissector, EtherType, Handoff, NetError, UnitWriter, internet_checksum};
use uast_core::GrammarName;

/// GRE: version 0 (RFC 2784 with RFC 2890's key and sequence number, and the
/// obsolete source routing of RFC 1701) and version 1, the enhanced GRE that
/// PPTP carries PPP in (RFC 2637), with a payload length, a call id and an
/// acknowledgment. The protocol type is an EtherType. A present checksum
/// covers the whole packet; its verdict is `checksum_valid`.
pub struct Gre;

impl Dissector for Gre {
    fn protocol(&self) -> GrammarName {
        "gre".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, flags) = unit.packed(
            "flags_version",
            0..2,
            &[
                ("checksum_present", bits(0, 1)),
                ("routing_present", bits(1, 1)),
                ("key_present", bits(2, 1)),
                ("sequence_present", bits(3, 1)),
                ("strict_source_route", bits(4, 1)),
                ("recursion_control", bits(5, 3)),
                ("acknowledgment_present", bits(8, 1)),
                ("reserved", bits(9, 4)),
                ("version", bits(13, 3)),
            ],
        )?;
        let flag = |bit: u32| flags & (0x8000 >> bit) != 0;
        let version = flags & 7;
        if version > 1 {
            return Err(NetError::Malformed(format!("GRE version {version}")));
        }
        let kind = unit.u16(2)?;
        unit.field("protocol_type", 2..4, kind)?;
        let mut at = 4;
        let routing = flag(1);
        if flag(0) || routing {
            unit.field("checksum", at..at + 2, unit.u16(at)?)?;
            let name = if routing { "offset" } else { "reserved1" };
            unit.field(name, at + 2..at + 4, unit.u16(at + 2)?)?;
            if flag(0) {
                unit.attribute("checksum_valid", internet_checksum(&[unit.bytes()]) == 0);
            }
            at += 4;
        }
        let mut length = None;
        if flag(2) {
            if version == 1 {
                let value = unit.u16(at)?;
                unit.field("payload_length", at..at + 2, value)?;
                length = Some(usize::from(value));
                unit.field("call_id", at + 2..at + 4, unit.u16(at + 2)?)?;
            } else {
                unit.field("key", at..at + 4, unit.u32(at)?)?;
            }
            at += 4;
        }
        if flag(3) {
            unit.field("sequence", at..at + 4, unit.u32(at)?)?;
            at += 4;
        }
        if version == 1 && flag(8) {
            unit.field("acknowledgment", at..at + 4, unit.u32(at)?)?;
            at += 4;
        }
        if routing {
            at = source_routes(unit, at)?;
        }
        // Enhanced GRE says how long its PPP payload is; what follows is not it.
        let end = match length {
            Some(length) if at + length > unit.len() => {
                return Err(NetError::Truncated {
                    offset: at,
                    needed: length,
                    available: unit.len() - at,
                });
            }
            Some(length) => at + length,
            None => unit.len(),
        };
        if end < unit.len() {
            unit.trailer("padding", end..unit.len(), 0u8)?;
        }
        Ok(Handoff::to(at..end, Demux::EtherType(EtherType(kind))))
    }
}

/// RFC 1701's source route entries, each an address family, an offset, a
/// length and the route, ending with a family and length of zero.
fn source_routes(unit: &mut UnitWriter<'_>, mut at: usize) -> Result<usize, NetError> {
    loop {
        let family = unit.u16(at)?;
        let len = usize::from(unit.u8(at + 3)?);
        let end = at + 4 + len;
        let mut fields = vec![
            unit.make_field("address_family", at..at + 2, family)?,
            unit.make_field("sre_offset", at + 2..at + 3, unit.u8(at + 2)?)?,
            unit.make_field("sre_length", at + 3..at + 4, len as u64)?,
        ];
        if len > 0 {
            let route = unit.slice(at + 4..end)?;
            fields.push(unit.make_field("routing_information", at + 4..end, hex(route))?);
        }
        unit.option(family, at..end, &fields)?;
        at = end;
        if family == 0 && len == 0 {
            return Ok(at);
        }
    }
}
