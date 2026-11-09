use super::ospf_reader::Reader;
use super::{checksum, header_v4, v4};
use crate::address::hex;
use crate::internet::bits;
use crate::wire::{bytes, number, packed};
use crate::{Dissector, Handoff, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId};

/// OSPF version 2 (RFC 2328) for IPv4 and version 3 (RFC 5340) for IPv6,
/// told apart by their version byte.
///
/// The header gives the version, packet type and length, the router and
/// area, the checksum, and version 2's authentication or version 3's
/// instance. Then a Hello's timers, routers and neighbors; a Database
/// Description's MTU, flags and sequence number; a Link State Request's
/// entries; and the link-state advertisements an Update carries or a
/// Database Description or Acknowledgment lists, each an option. An
/// advertisement's header is read field by field, and so is the body of
/// version 2's router, network, summary and external advertisements;
/// other bodies stay bytes. Version 2's checksum covers the packet without
/// its authentication field; version 3's adds IPv6's pseudo-header. A
/// cryptographic digest after the packet is a trailer.
pub struct Ospf;

/// OSPF's IP protocol number.
const PROTOCOL: u8 = 89;

impl Dissector for Ospf {
    fn protocol(&self) -> GrammarName {
        "ospf".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let version = unit.u8(0)?;
        let kind = unit.u8(1)?;
        let length = usize::from(unit.u16(2)?);
        let header = match version {
            2 => 24,
            3 => 16,
            _ => return Err(NetError::Malformed(format!("OSPF version {version}"))),
        };
        if length < header || length > unit.len() {
            return Err(NetError::Malformed(format!(
                "an OSPF packet of {length} bytes in {}",
                unit.len()
            )));
        }
        unit.field("version", 0..1, version)?;
        unit.field("type", 1..2, kind)?;
        unit.field("packet_length", 2..4, length as u64)?;
        header_v4(unit, "router_id", 4)?;
        header_v4(unit, "area_id", 8)?;
        unit.field("checksum", 12..14, unit.u16(12)?)?;
        let v3 = version == 3;
        if v3 {
            unit.field("instance_id", 14..15, unit.u8(14)?)?;
            unit.field("reserved", 15..16, unit.u8(15)?)?;
            checksum(unit, PROTOCOL, 0..length, true)?;
        } else {
            let au_type = unit.u16(14)?;
            unit.field("au_type", 14..16, au_type)?;
            if au_type == 2 {
                unit.field("reserved", 16..18, unit.u16(16)?)?;
                unit.field("key_id", 18..19, unit.u8(18)?)?;
                unit.field("auth_data_length", 19..20, unit.u8(19)?)?;
                unit.field("crypto_sequence_number", 20..24, unit.u32(20)?)?;
            } else {
                unit.field("authentication", 16..24, hex(unit.slice(16..24)?))?;
                let sum = crate::internet_checksum(&[unit.slice(0..16)?, unit.slice(24..length)?]);
                unit.attribute("checksum_valid", sum == 0);
            }
        }
        let body = header..length;
        let reader = Reader::new(v3);
        match kind {
            1 => reader.hello(unit, body)?,
            2 => reader.description(unit, body)?,
            3 => reader.request(unit, body)?,
            4 => reader.update(unit, body)?,
            5 => reader.headers(unit, body)?,
            _ => {
                if !body.is_empty() {
                    unit.field("body", body.clone(), hex(unit.slice(body)?))?;
                }
            }
        }
        if length < unit.len() {
            let rest = length..unit.len();
            unit.trailer("authentication_data", rest.clone(), hex(unit.slice(rest)?))?;
        }
        Ok(Handoff::none())
    }
}

/// The body of a version 2 router, network, summary or AS-external LSA.
pub(super) fn lsa_body(
    unit: &mut UnitWriter<'_>,
    kind: u16,
    body: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let at = body.start;
    let mut nodes = Vec::new();
    match kind {
        1 => {
            let flags = unit.u8(at)?;
            let byte = at..at + 1;
            let subfields = [
                unit.make_bit_field("virtual_link", byte.clone(), bits(5, 1), flags & 4 != 0)?,
                unit.make_bit_field("external", byte.clone(), bits(6, 1), flags & 2 != 0)?,
                unit.make_bit_field("border", byte.clone(), bits(7, 1), flags & 1 != 0)?,
            ];
            nodes.push(packed(unit, "flags", byte, flags.into(), &subfields)?);
            nodes.push(number(unit, "reserved", at + 1, 1)?.0);
            let (field, links) = number(unit, "number_of_links", at + 2, 2)?;
            nodes.push(field);
            let mut cursor = at + 4;
            for _ in 0..links {
                let tos = usize::from(unit.u8(cursor + 9)?);
                let end = cursor + 12 + tos * 4;
                let mut children = vec![
                    v4(unit, "link_id", cursor)?,
                    v4(unit, "link_data", cursor + 4)?,
                    number(unit, "link_type", cursor + 8, 1)?.0,
                    number(unit, "tos_count", cursor + 9, 1)?.0,
                    number(unit, "metric", cursor + 10, 2)?.0,
                ];
                for start in (cursor + 12..end).step_by(4) {
                    children.push(bytes(unit, "tos_metric", start..start + 4)?);
                }
                nodes.push(crate::wire::group(unit, "link", cursor..end, &children)?);
                cursor = end;
            }
            if cursor != body.end {
                return Err(NetError::Malformed("a router LSA's links".into()));
            }
        }
        2 => {
            nodes.push(v4(unit, "network_mask", at)?);
            if !(body.len() - 4).is_multiple_of(4) {
                return Err(NetError::Malformed("a network LSA's routers".into()));
            }
            for start in (at + 4..body.end).step_by(4) {
                nodes.push(v4(unit, "attached_router", start)?);
            }
        }
        3 | 4 => {
            nodes.push(v4(unit, "network_mask", at)?);
            nodes.push(number(unit, "reserved", at + 4, 1)?.0);
            nodes.push(number(unit, "metric", at + 5, 3)?.0);
            if body.len() > 8 {
                nodes.push(bytes(unit, "tos_metrics", at + 8..body.end)?);
            }
        }
        5 | 7 => {
            if body.len() < 16 || !(body.len() - 16).is_multiple_of(12) {
                return Err(NetError::Malformed("an external LSA's length".into()));
            }
            nodes.push(v4(unit, "network_mask", at)?);
            let flags = unit.u8(at + 4)?;
            let byte = at + 4..at + 5;
            let subfields =
                [unit.make_bit_field("external_type_2", byte.clone(), bits(0, 1), flags >> 7)?];
            nodes.push(packed(unit, "flags", byte, flags.into(), &subfields)?);
            nodes.push(number(unit, "metric", at + 5, 3)?.0);
            nodes.push(v4(unit, "forwarding_address", at + 8)?);
            nodes.push(number(unit, "external_route_tag", at + 12, 4)?.0);
            // Each further TOS repeats the flags, metric, address and tag.
            for start in (at + 16..body.end).step_by(12) {
                let flags = unit.u8(start)?;
                let byte = start..start + 1;
                let subfields = [
                    unit.make_bit_field("external_type_2", byte.clone(), bits(0, 1), flags >> 7)?,
                    unit.make_bit_field("tos", byte.clone(), bits(1, 7), flags & 0x7F)?,
                ];
                let children = [
                    packed(unit, "flags", byte, flags.into(), &subfields)?,
                    number(unit, "metric", start + 1, 3)?.0,
                    v4(unit, "forwarding_address", start + 4)?,
                    number(unit, "external_route_tag", start + 8, 4)?.0,
                ];
                nodes.push(crate::wire::group(
                    unit,
                    "tos_entry",
                    start..start + 12,
                    &children,
                )?);
            }
        }
        _ => return Err(NetError::Malformed("kept as bytes".into())),
    }
    Ok(nodes)
}
