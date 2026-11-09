use super::{v4, v6};
use crate::internet::bits;
use crate::wire::{bytes, each_message, group, number, or_bytes, uint};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// BGP-4 (RFC 4271) and the extensions every speaker sends: capabilities
/// (RFC 5492), multiprotocol routes (RFC 4760), four-byte AS numbers
/// (RFC 6793), communities (RFC 1997) and route refresh (RFC 2918).
///
/// Each message is a message: its marker, length and type, then an OPEN's
/// version, AS, hold time, identifier and parameters with their
/// capabilities; an UPDATE's withdrawn routes, path attributes and routes;
/// a NOTIFICATION's error; a ROUTE-REFRESH's address family. An AS path's
/// numbers are two or four bytes as the session agreed in the OPEN, which
/// another direction of the conversation holds, so they are read as four
/// when that fills the path exactly and as two otherwise. A message the
/// bytes end inside keeps its rest as a fragment.
pub struct Bgp;

impl Dissector for Bgp {
    fn protocol(&self) -> GrammarName {
        "bgp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        each_message(unit, 0, message)
    }
}

fn message(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    if unit.slice(at..at + 16)?.iter().any(|&byte| byte != 0xFF) {
        return Err(NetError::Malformed(format!(
            "a BGP marker at {at} is not all ones"
        )));
    }
    let length = usize::from(unit.u16(at + 16)?);
    let kind = unit.u8(at + 18)?;
    if length < 19 {
        return Err(NetError::Malformed(format!(
            "a BGP message of {length} bytes"
        )));
    }
    let mut children = vec![
        bytes(unit, "marker", at..at + 16)?,
        unit.make_field("length", at + 16..at + 18, length as u64)?,
        unit.make_field("type", at + 18..at + 19, kind)?,
    ];
    let name = match kind {
        1 => "open",
        2 => "update",
        3 => "notification",
        4 => "keepalive",
        5 => "route_refresh",
        _ => "message",
    };
    let end = at + length;
    if end > unit.len() {
        if at + 19 < unit.len() {
            children.push(unit.make_payload(at + 19..unit.len(), PayloadReason::Fragment, None)?);
        }
        let len = unit.len();
        return Ok((node(unit, name, at..len, &children)?, len));
    }
    let body = at + 19..end;
    children.extend(or_bytes(unit, "body", body.clone(), |unit| match kind {
        1 => open(unit, body),
        2 => update(unit, body),
        3 => notification(unit, body),
        4 if body.is_empty() => Ok(Vec::new()),
        5 => route_refresh(unit, body),
        _ => Err(NetError::Malformed(format!("BGP message type {kind}"))),
    })?);
    Ok((node(unit, name, at..end, &children)?, end))
}

fn node(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    unit.node(
        WireNode::Message,
        range,
        vec![
            ("name", FieldValue::Text(name.into())),
            ("language", FieldValue::Text("code:bgp".into())),
        ],
        children,
    )
}

/// The rest must be exactly `range`.
fn fills(range: &Range<usize>, at: usize, what: &str) -> Result<(), NetError> {
    if at == range.end {
        Ok(())
    } else {
        Err(NetError::Malformed(format!(
            "{what} ends at {at}, not {}",
            range.end
        )))
    }
}

fn open(unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let at = body.start;
    let mut nodes = vec![
        number(unit, "version", at, 1)?.0,
        number(unit, "my_autonomous_system", at + 1, 2)?.0,
        number(unit, "hold_time", at + 3, 2)?.0,
        v4(unit, "bgp_identifier", at + 5)?,
    ];
    let (field, length) = number(unit, "optional_parameters_length", at + 9, 1)?;
    nodes.push(field);
    let mut cursor = at + 10;
    let end = cursor + length as usize;
    if end > body.end {
        return Err(NetError::Malformed(
            "BGP parameters overrun the OPEN".into(),
        ));
    }
    while cursor < end {
        let kind = unit.u8(cursor)?;
        let size = usize::from(unit.u8(cursor + 1)?);
        let stop = cursor + 2 + size;
        if stop > end {
            return Err(NetError::Malformed("a BGP parameter overruns".into()));
        }
        let mut children = vec![
            unit.make_field("parameter_type", cursor..cursor + 1, kind)?,
            unit.make_field("parameter_length", cursor + 1..cursor + 2, size as u64)?,
        ];
        if kind == 2 {
            let mut at = cursor + 2;
            while at < stop {
                let (capability, next) = capability(unit, at, stop)?;
                children.push(capability);
                at = next;
            }
        } else if size > 0 {
            children.push(bytes(unit, "parameter_value", cursor + 2..stop)?);
        }
        nodes.push(group(unit, "parameter", cursor..stop, &children)?);
        cursor = stop;
    }
    fills(&body, cursor, "the OPEN")?;
    Ok(nodes)
}

/// One capability (RFC 5492), and where it ends.
fn capability(
    unit: &mut UnitWriter<'_>,
    at: usize,
    limit: usize,
) -> Result<(NodeId, usize), NetError> {
    let code = unit.u8(at)?;
    let size = usize::from(unit.u8(at + 1)?);
    let end = at + 2 + size;
    if end > limit {
        return Err(NetError::Malformed("a BGP capability overruns".into()));
    }
    let mut children = vec![
        unit.make_field("capability_code", at..at + 1, code)?,
        unit.make_field("capability_length", at + 1..at + 2, size as u64)?,
    ];
    let value = at + 2;
    match (code, size) {
        (1, 4) => {
            children.push(number(unit, "afi", value, 2)?.0);
            children.push(number(unit, "reserved", value + 2, 1)?.0);
            children.push(number(unit, "safi", value + 3, 1)?.0);
        }
        (65, 4) => children.push(number(unit, "autonomous_system", value, 4)?.0),
        (_, 0) => {}
        _ => children.push(bytes(unit, "capability_value", value..end)?),
    }
    Ok((group(unit, "capability", at..end, &children)?, end))
}

fn update(unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let at = body.start;
    let (field, withdrawn) = number(unit, "withdrawn_routes_length", at, 2)?;
    let mut nodes = vec![field];
    let start = at + 2;
    let stop = start + withdrawn as usize;
    if stop + 2 > body.end {
        return Err(NetError::Malformed("BGP withdrawn routes overrun".into()));
    }
    nodes.extend(prefixes(unit, "withdrawn_route", start..stop, false)?);
    let (field, attributes) = number(unit, "total_path_attribute_length", stop, 2)?;
    nodes.push(field);
    let mut cursor = stop + 2;
    let end = cursor + attributes as usize;
    if end > body.end {
        return Err(NetError::Malformed("BGP path attributes overrun".into()));
    }
    while cursor < end {
        let (attribute, next) = attribute(unit, cursor, end)?;
        nodes.push(attribute);
        cursor = next;
    }
    nodes.extend(prefixes(unit, "nlri", end..body.end, false)?);
    Ok(nodes)
}

/// Prefixes, each a length in bits and as many bytes as that needs, filling
/// `range`.
fn prefixes(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
    six: bool,
) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = Vec::new();
    let mut at = range.start;
    let width = if six { 16 } else { 4 };
    while at < range.end {
        let length = unit.u8(at)?;
        if usize::from(length) > width * 8 {
            return Err(NetError::Malformed(format!(
                "a BGP prefix of {length} bits"
            )));
        }
        let size = usize::from(length).div_ceil(8);
        let end = at + 1 + size;
        if end > range.end {
            return Err(NetError::Malformed("a BGP prefix overruns".into()));
        }
        let mut address = [0u8; 16];
        address[..size].copy_from_slice(unit.slice(at + 1..end)?);
        let text = if six {
            crate::address::ipv6(&address).expect("16 bytes")
        } else {
            crate::address::ipv4(&address[..4]).expect("4 bytes")
        };
        // A default route's prefix takes no bytes.
        let children = [
            unit.make_field("prefix_length", at..at + 1, length)?,
            unit.make_field("prefix", at + 1..end, format!("{text}/{length}"))?,
        ];
        nodes.push(group(unit, name, at..end, &children)?);
        at = end;
    }
    Ok(nodes)
}

/// One path attribute, and where it ends.
fn attribute(
    unit: &mut UnitWriter<'_>,
    at: usize,
    limit: usize,
) -> Result<(NodeId, usize), NetError> {
    let flags = unit.u8(at)?;
    let code = unit.u8(at + 1)?;
    let extended = flags & 0x10 != 0;
    let width = if extended { 2 } else { 1 };
    let size = uint(unit, at + 2, width)? as usize;
    let value = at + 2 + width;
    let end = value + size;
    if end > limit {
        return Err(NetError::Malformed(format!(
            "BGP path attribute {code} overruns"
        )));
    }
    let byte = at..at + 1;
    let subfields = [
        unit.make_bit_field("optional", byte.clone(), bits(0, 1), flags & 0x80 != 0)?,
        unit.make_bit_field("transitive", byte.clone(), bits(1, 1), flags & 0x40 != 0)?,
        unit.make_bit_field("partial", byte.clone(), bits(2, 1), flags & 0x20 != 0)?,
        unit.make_bit_field("extended_length", byte.clone(), bits(3, 1), extended)?,
    ];
    let mut children = vec![
        crate::wire::packed(unit, "attribute_flags", byte, flags.into(), &subfields)?,
        unit.make_field("type_code", at + 1..at + 2, code)?,
        unit.make_field("attribute_length", at + 2..value, size as u64)?,
    ];
    let range = value..end;
    children.extend(or_bytes(unit, "attribute_value", range.clone(), |unit| {
        attribute_value(unit, code, range)
    })?);
    Ok((group(unit, "path_attribute", at..end, &children)?, end))
}

fn attribute_value(
    unit: &mut UnitWriter<'_>,
    code: u8,
    range: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let at = range.start;
    let size = range.len();
    let exactly = |want: usize| {
        if size == want {
            Ok(())
        } else {
            Err(NetError::Malformed(format!(
                "BGP attribute {code} of {size} bytes"
            )))
        }
    };
    Ok(match code {
        1 => {
            exactly(1)?;
            vec![number(unit, "origin", at, 1)?.0]
        }
        2 | 17 => as_path(unit, range, code == 17)?,
        3 => {
            exactly(4)?;
            vec![v4(unit, "next_hop", at)?]
        }
        4 => {
            exactly(4)?;
            vec![number(unit, "multi_exit_disc", at, 4)?.0]
        }
        5 => {
            exactly(4)?;
            vec![number(unit, "local_pref", at, 4)?.0]
        }
        6 => {
            exactly(0)?;
            Vec::new()
        }
        7 | 18 => {
            let width = if code == 18 || size == 8 { 4 } else { 2 };
            exactly(width + 4)?;
            vec![
                number(unit, "aggregator_as", at, width)?.0,
                v4(unit, "aggregator_address", at + width)?,
            ]
        }
        8 => {
            if !size.is_multiple_of(4) {
                return Err(NetError::Malformed("BGP communities".into()));
            }
            let mut nodes = Vec::new();
            for start in range.step_by(4) {
                let text = format!("{}:{}", unit.u16(start)?, unit.u16(start + 2)?);
                nodes.push(unit.make_field("community", start..start + 4, text)?);
            }
            nodes
        }
        14 => mp_reach(unit, range)?,
        15 => {
            let afi = unit.u16(at)?;
            let safi = unit.u8(at + 2)?;
            let mut nodes = vec![
                number(unit, "afi", at, 2)?.0,
                number(unit, "safi", at + 2, 1)?.0,
            ];
            nodes.extend(routes(
                unit,
                "withdrawn_route",
                afi,
                safi,
                at + 3..range.end,
            )?);
            nodes
        }
        _ if size == 0 => Vec::new(),
        _ => return Err(NetError::Malformed(format!("BGP attribute {code}"))),
    })
}

/// An AS path's segments, with numbers of four bytes when that reading fills
/// it exactly (or always, for AS4_PATH) and of two otherwise.
fn as_path(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
    four_only: bool,
) -> Result<Vec<NodeId>, NetError> {
    let fits = |width: usize| -> bool {
        let mut at = range.start;
        while at < range.end {
            let (Ok(kind), Ok(count)) = (unit.u8(at), unit.u8(at + 1)) else {
                return false;
            };
            if !(1..=4).contains(&kind) {
                return false;
            }
            at += 2 + usize::from(count) * width;
        }
        at == range.end
    };
    let width = if four_only || fits(4) {
        4
    } else if fits(2) {
        2
    } else {
        return Err(NetError::Malformed("a BGP AS path".into()));
    };
    let mut nodes = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let count = usize::from(unit.u8(at + 1)?);
        let end = at + 2 + count * width;
        let mut children = vec![
            number(unit, "segment_type", at, 1)?.0,
            number(unit, "segment_length", at + 1, 1)?.0,
        ];
        for start in (at + 2..end).step_by(width) {
            children.push(number(unit, "autonomous_system", start, width)?.0);
        }
        nodes.push(group(unit, "segment", at..end, &children)?);
        at = end;
    }
    Ok(nodes)
}

/// MP_REACH_NLRI: an address family, a next hop, a reserved byte and the
/// routes.
fn mp_reach(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let at = range.start;
    let afi = unit.u16(at)?;
    let safi = unit.u8(at + 2)?;
    let hop = usize::from(unit.u8(at + 3)?);
    let start = at + 4;
    let stop = start + hop;
    if stop + 1 > range.end {
        return Err(NetError::Malformed("an MP_REACH_NLRI next hop".into()));
    }
    let mut nodes = vec![
        number(unit, "afi", at, 2)?.0,
        number(unit, "safi", at + 2, 1)?.0,
        number(unit, "next_hop_length", at + 3, 1)?.0,
    ];
    match (afi, hop) {
        (1, 4) => nodes.push(v4(unit, "next_hop", start)?),
        (2, 16) => nodes.push(v6(unit, "next_hop", start)?),
        (2, 32) => {
            nodes.push(v6(unit, "next_hop", start)?);
            nodes.push(v6(unit, "link_local_next_hop", start + 16)?);
        }
        (_, 0) => {}
        _ => nodes.push(bytes(unit, "next_hop", start..stop)?),
    }
    nodes.push(number(unit, "reserved", stop, 1)?.0);
    nodes.extend(routes(unit, "nlri", afi, safi, stop + 1..range.end)?);
    Ok(nodes)
}

/// Multiprotocol routes: IPv4 or IPv6 prefixes for those families' unicast
/// and multicast, and bytes for the rest (labeled and VPN routes, among
/// others), whose prefixes carry more than a length.
fn routes(
    unit: &mut UnitWriter<'_>,
    name: &str,
    afi: u16,
    safi: u8,
    range: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    if matches!((afi, safi), (1 | 2, 1 | 2)) {
        prefixes(unit, name, range, afi == 2)
    } else if range.is_empty() {
        Ok(Vec::new())
    } else {
        Ok(vec![bytes(unit, name, range)?])
    }
}

fn notification(unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let at = body.start;
    let mut nodes = vec![
        number(unit, "error_code", at, 1)?.0,
        number(unit, "error_subcode", at + 1, 1)?.0,
    ];
    if at + 2 < body.end {
        nodes.push(bytes(unit, "data", at + 2..body.end)?);
    }
    Ok(nodes)
}

fn route_refresh(unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    if body.len() != 4 {
        return Err(NetError::Malformed("a BGP ROUTE-REFRESH".into()));
    }
    let at = body.start;
    Ok(vec![
        number(unit, "afi", at, 2)?.0,
        number(unit, "reserved", at + 2, 1)?.0,
        number(unit, "safi", at + 3, 1)?.0,
    ])
}
