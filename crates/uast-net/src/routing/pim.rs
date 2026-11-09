use super::{checksum, v4, v6};
use crate::address::hex;
use crate::internet::bits;
use crate::wire::{bytes, group, number, packed};
use crate::{Demux, Dissector, Handoff, NetError, UnitWriter};
use std::net::IpAddr;
use std::ops::Range;
use uast_core::{GrammarName, NodeId};

/// PIM version 2 (RFC 7761): the version and type, a reserved byte and the
/// checksum, then a Hello's options; a Register's flags and the multicast
/// packet it carries, which is read as IP; a Register-Stop's group and
/// source; a Join/Prune's upstream neighbor and groups, each with the
/// sources it joins and prunes; a Bootstrap's router and the rest as
/// bytes; an Assert's group, source and metrics. Addresses are in PIM's
/// encodings, each a family, an encoding type, flags and a mask length
/// where it has them, and the address. The checksum covers the message (a
/// Register's first eight bytes only), with IPv6's pseudo-header over IPv6.
pub struct Pim;

/// PIM's IP protocol number.
const PROTOCOL: u8 = 103;

impl Dissector for Pim {
    fn protocol(&self) -> GrammarName {
        "pim".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let first = unit.u8(0)?;
        if first >> 4 != 2 {
            return Err(NetError::Malformed(format!("PIM version {}", first >> 4)));
        }
        let kind = first & 0x0F;
        unit.packed(
            "version_type",
            0..1,
            &[("version", bits(0, 4)), ("type", bits(4, 4))],
        )?;
        unit.field("reserved", 1..2, unit.u8(1)?)?;
        unit.field("checksum", 2..4, unit.u16(2)?)?;
        let six = matches!(
            unit.endpoints().map(|endpoints| endpoints.source),
            Some(IpAddr::V6(_))
        );
        let covered = if kind == 1 {
            8.min(unit.len())
        } else {
            unit.len()
        };
        checksum(unit, PROTOCOL, 0..covered, six)?;
        let len = unit.len();
        let mut at = 4;
        match kind {
            0 => {
                while at < len {
                    let option = unit.u16(at)?;
                    let size = usize::from(unit.u16(at + 2)?);
                    let end = at + 4 + size;
                    unit.slice(at..end)?;
                    let mut fields = vec![
                        number(unit, "option_type", at, 2)?.0,
                        number(unit, "option_length", at + 2, 2)?.0,
                    ];
                    match (option, size) {
                        (1, 2) => fields.push(number(unit, "holdtime", at + 4, 2)?.0),
                        (19, 4) => fields.push(number(unit, "dr_priority", at + 4, 4)?.0),
                        (20, 4) => fields.push(number(unit, "generation_id", at + 4, 4)?.0),
                        (_, 0) => {}
                        _ => fields.push(bytes(unit, "option_value", at + 4..end)?),
                    }
                    unit.option(option, at..end, &fields)?;
                    at = end;
                }
            }
            1 => {
                unit.packed(
                    "flags",
                    4..8,
                    &[
                        ("border", bits(0, 1)),
                        ("null_register", bits(1, 1)),
                        ("reserved", bits(2, 30)),
                    ],
                )?;
                if len > 8 {
                    return Ok(Handoff::to(8..len, Demux::IpVersion));
                }
                at = 8;
            }
            2 => {
                at = header(unit, |unit| group_address(unit, "group_address", at))?;
                at = header(unit, |unit| unicast(unit, "source_address", at))?;
            }
            3 | 6 | 7 => {
                at = header(unit, |unit| unicast(unit, "upstream_neighbor", at))?;
                unit.field("reserved2", at..at + 1, unit.u8(at)?)?;
                let groups = unit.u8(at + 1)?;
                unit.field("num_groups", at + 1..at + 2, groups)?;
                unit.field("holdtime", at + 2..at + 4, unit.u16(at + 2)?)?;
                at += 4;
                for _ in 0..groups {
                    at = join_group(unit, at)?;
                }
            }
            4 => {
                unit.field("fragment_tag", 4..6, unit.u16(4)?)?;
                unit.field("hash_mask_length", 6..7, unit.u8(6)?)?;
                unit.field("bsr_priority", 7..8, unit.u8(7)?)?;
                at = header(unit, |unit| unicast(unit, "bsr_address", 8))?;
                if at < len {
                    unit.field("group_records", at..len, hex(unit.slice(at..len)?))?;
                    at = len;
                }
            }
            5 => {
                at = header(unit, |unit| group_address(unit, "group_address", at))?;
                at = header(unit, |unit| unicast(unit, "source_address", at))?;
                unit.packed(
                    "metric_preference",
                    at..at + 4,
                    &[("rpt", bits(0, 1)), ("preference", bits(1, 31))],
                )?;
                unit.field("metric", at + 4..at + 8, unit.u32(at + 4)?)?;
                at += 8;
            }
            _ => {}
        }
        if at < len {
            unit.field("body", at..len, hex(unit.slice(at..len)?))?;
        }
        Ok(Handoff::none())
    }
}

/// Writes an encoded address into the header, and returns where it ends.
fn header(
    unit: &mut UnitWriter<'_>,
    read: impl FnOnce(&mut UnitWriter<'_>) -> Result<(NodeId, usize), NetError>,
) -> Result<usize, NetError> {
    let (node, end) = read(unit)?;
    unit.header.push(node);
    Ok(end)
}

/// The address after a family and encoding type, and where it ends.
fn address(unit: &mut UnitWriter<'_>, family: u8, at: usize) -> Result<(NodeId, usize), NetError> {
    match family {
        1 => Ok((v4(unit, "address", at)?, at + 4)),
        2 => Ok((v6(unit, "address", at)?, at + 16)),
        _ => Err(NetError::Malformed(format!("PIM address family {family}"))),
    }
}

/// An encoded-unicast address.
fn unicast(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<(NodeId, usize), NetError> {
    let family = unit.u8(at)?;
    let mut children = vec![
        number(unit, "address_family", at, 1)?.0,
        number(unit, "encoding_type", at + 1, 1)?.0,
    ];
    let (field, end) = address(unit, family, at + 2)?;
    children.push(field);
    Ok((group(unit, name, at..end, &children)?, end))
}

/// An encoded-group address.
fn group_address(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
) -> Result<(NodeId, usize), NetError> {
    let flags = unit.u8(at + 2)?;
    let byte = at + 2..at + 3;
    let subfields = [
        unit.make_bit_field("bidirectional", byte.clone(), bits(0, 1), flags >> 7)?,
        unit.make_bit_field("admin_scope", byte.clone(), bits(7, 1), flags & 1)?,
    ];
    encoded(unit, name, at, flags, &subfields)
}

/// An encoded-source address.
fn source(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<(NodeId, usize), NetError> {
    let flags = unit.u8(at + 2)?;
    let byte = at + 2..at + 3;
    let subfields = [
        unit.make_bit_field("sparse", byte.clone(), bits(5, 1), (flags >> 2) & 1)?,
        unit.make_bit_field("wildcard", byte.clone(), bits(6, 1), (flags >> 1) & 1)?,
        unit.make_bit_field("rpt", byte.clone(), bits(7, 1), flags & 1)?,
    ];
    encoded(unit, name, at, flags, &subfields)
}

fn encoded(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    flags: u8,
    subfields: &[NodeId],
) -> Result<(NodeId, usize), NetError> {
    let family = unit.u8(at)?;
    let mut children = vec![
        number(unit, "address_family", at, 1)?.0,
        number(unit, "encoding_type", at + 1, 1)?.0,
        packed(unit, "flags", at + 2..at + 3, flags.into(), subfields)?,
        number(unit, "mask_length", at + 3, 1)?.0,
    ];
    let (field, end) = address(unit, family, at + 4)?;
    children.push(field);
    Ok((group(unit, name, at..end, &children)?, end))
}

/// One group of a Join/Prune, as an option, and where it ends.
fn join_group(unit: &mut UnitWriter<'_>, at: usize) -> Result<usize, NetError> {
    let (group_node, mut cursor) = group_address(unit, "multicast_group_address", at)?;
    let joined = unit.u16(cursor)?;
    let pruned = unit.u16(cursor + 2)?;
    let mut fields = vec![
        group_node,
        number(unit, "number_of_joined_sources", cursor, 2)?.0,
        number(unit, "number_of_pruned_sources", cursor + 2, 2)?.0,
    ];
    cursor += 4;
    for (count, name) in [(joined, "joined_source"), (pruned, "pruned_source")] {
        for _ in 0..count {
            let (node, end) = source(unit, name, cursor)?;
            fields.push(node);
            cursor = end;
        }
    }
    let range: Range<usize> = at..cursor;
    unit.option("group", range, &fields)?;
    Ok(cursor)
}
