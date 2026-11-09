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
        let reader = Reader { v3 };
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

/// Reads the bodies of one version.
struct Reader {
    v3: bool,
}

impl Reader {
    fn hello(&self, unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<(), NetError> {
        let at = body.start;
        if body.len() < 20 || !(body.len() - 20).is_multiple_of(4) {
            return Err(NetError::Malformed("an OSPF Hello's length".into()));
        }
        if self.v3 {
            unit.field("interface_id", at..at + 4, unit.u32(at)?)?;
            unit.field("router_priority", at + 4..at + 5, unit.u8(at + 4)?)?;
            unit.field(
                "options",
                at + 5..at + 8,
                crate::wire::uint(unit, at + 5, 3)?,
            )?;
            unit.field("hello_interval", at + 8..at + 10, unit.u16(at + 8)?)?;
            unit.field("router_dead_interval", at + 10..at + 12, unit.u16(at + 10)?)?;
        } else {
            header_v4(unit, "network_mask", at)?;
            unit.field("hello_interval", at + 4..at + 6, unit.u16(at + 4)?)?;
            unit.field("options", at + 6..at + 7, unit.u8(at + 6)?)?;
            unit.field("router_priority", at + 7..at + 8, unit.u8(at + 7)?)?;
            unit.field("router_dead_interval", at + 8..at + 12, unit.u32(at + 8)?)?;
        }
        header_v4(unit, "designated_router", at + 12)?;
        header_v4(unit, "backup_designated_router", at + 16)?;
        for start in (at + 20..body.end).step_by(4) {
            header_v4(unit, "neighbor", start)?;
        }
        Ok(())
    }

    fn description(&self, unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<(), NetError> {
        let at = body.start;
        let (flags_at, next) = if self.v3 {
            unit.field("reserved", at..at + 1, unit.u8(at)?)?;
            unit.field(
                "options",
                at + 1..at + 4,
                crate::wire::uint(unit, at + 1, 3)?,
            )?;
            unit.field("interface_mtu", at + 4..at + 6, unit.u16(at + 4)?)?;
            unit.field("reserved2", at + 6..at + 7, unit.u8(at + 6)?)?;
            (at + 7, at + 8)
        } else {
            unit.field("interface_mtu", at..at + 2, unit.u16(at)?)?;
            unit.field("options", at + 2..at + 3, unit.u8(at + 2)?)?;
            (at + 3, at + 4)
        };
        unit.packed(
            "flags",
            flags_at..flags_at + 1,
            &[
                ("reserved", bits(0, 5)),
                ("init", bits(5, 1)),
                ("more", bits(6, 1)),
                ("master", bits(7, 1)),
            ],
        )?;
        unit.field("dd_sequence_number", next..next + 4, unit.u32(next)?)?;
        self.headers(unit, next + 4..body.end)
    }

    fn request(&self, unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<(), NetError> {
        if !body.len().is_multiple_of(12) {
            return Err(NetError::Malformed(
                "OSPF Link State Request entries".into(),
            ));
        }
        for at in body.step_by(12) {
            let kind = if self.v3 {
                vec![
                    number(unit, "reserved", at, 2)?.0,
                    number(unit, "ls_type", at + 2, 2)?.0,
                ]
            } else {
                vec![number(unit, "ls_type", at, 4)?.0]
            };
            let mut fields = kind;
            fields.push(v4(unit, "link_state_id", at + 4)?);
            fields.push(v4(unit, "advertising_router", at + 8)?);
            let ls_type = unit.u16(at + 2)?;
            unit.option(ls_type, at..at + 12, &fields)?;
        }
        Ok(())
    }

    fn update(&self, unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<(), NetError> {
        let at = body.start;
        let count = unit.u32(at)?;
        unit.field("number_of_lsas", at..at + 4, count)?;
        let mut cursor = at + 4;
        for _ in 0..count {
            let length = usize::from(unit.u16(cursor + 18)?);
            let end = cursor + length;
            if length < 20 || end > body.end {
                return Err(NetError::Malformed("an OSPF LSA's length".into()));
            }
            self.advertisement(unit, cursor..end)?;
            cursor = end;
        }
        if cursor != body.end {
            return Err(NetError::Malformed(
                "bytes after an OSPF Update's LSAs".into(),
            ));
        }
        Ok(())
    }

    /// LSA headers, each an option, filling `body`.
    fn headers(&self, unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<(), NetError> {
        if !body.len().is_multiple_of(20) {
            return Err(NetError::Malformed("OSPF LSA headers".into()));
        }
        for at in body.step_by(20) {
            let (kind, fields) = self.lsa_header(unit, at)?;
            unit.option(kind, at..at + 20, &fields)?;
        }
        Ok(())
    }

    /// An LSA header's fields and its type.
    fn lsa_header(
        &self,
        unit: &mut UnitWriter<'_>,
        at: usize,
    ) -> Result<(u16, Vec<NodeId>), NetError> {
        let mut fields = vec![number(unit, "ls_age", at, 2)?.0];
        let kind = if self.v3 {
            fields.push(number(unit, "ls_type", at + 2, 2)?.0);
            unit.u16(at + 2)?
        } else {
            fields.push(number(unit, "options", at + 2, 1)?.0);
            fields.push(number(unit, "ls_type", at + 3, 1)?.0);
            u16::from(unit.u8(at + 3)?)
        };
        fields.push(v4(unit, "link_state_id", at + 4)?);
        fields.push(v4(unit, "advertising_router", at + 8)?);
        fields.push(number(unit, "ls_sequence_number", at + 12, 4)?.0);
        fields.push(number(unit, "ls_checksum", at + 16, 2)?.0);
        fields.push(number(unit, "length", at + 18, 2)?.0);
        Ok((kind, fields))
    }

    /// One LSA, header and body, as an option.
    fn advertisement(
        &self,
        unit: &mut UnitWriter<'_>,
        range: Range<usize>,
    ) -> Result<(), NetError> {
        let (kind, mut fields) = self.lsa_header(unit, range.start)?;
        let body = range.start + 20..range.end;
        let mark = unit.mark();
        let read = if self.v3 {
            Err(NetError::Malformed("kept as bytes".into()))
        } else {
            lsa_body(unit, kind, body.clone())
        };
        match read {
            Ok(nodes) => fields.extend(nodes),
            Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
            Err(_) => {
                unit.rollback(mark);
                if !body.is_empty() {
                    fields.push(bytes(unit, "body", body)?);
                }
            }
        }
        unit.option(kind, range, &fields)?;
        Ok(())
    }
}

/// The body of a version 2 router, network, summary or AS-external LSA.
fn lsa_body(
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
            if body.len() != 16 {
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
        }
        _ => return Err(NetError::Malformed("kept as bytes".into())),
    }
    Ok(nodes)
}
