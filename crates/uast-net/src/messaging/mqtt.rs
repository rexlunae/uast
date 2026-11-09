use super::mqtt_properties::{properties, string, varint};
use crate::internet::bits;
use crate::wire::{bytes, each_message, number, packed};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// MQTT 3.1, 3.1.1 and 5.0 (OASIS), each control packet a message: its
/// type and flags, its remaining length, then the variable header and
/// payload its type defines — a CONNECT's protocol name, level, flags,
/// keep-alive, client id, will, user name and password; a PUBLISH's topic,
/// packet id and application message, kept as data; SUBSCRIBE's topic
/// filters with their options; acknowledgments' packet ids and reason
/// codes. Version 5 adds properties to most packets; they are read when
/// the unit is said to be version 5 or a CONNECT earlier in the same bytes
/// gives level 5, since a packet does not say which version it is.
pub struct Mqtt;

impl Dissector for Mqtt {
    fn protocol(&self) -> GrammarName {
        "mqtt".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut five = unit
            .version()
            .is_some_and(|version| version.as_str() == "5");
        each_message(unit, 0, |unit, at| packet(unit, at, &mut five))
    }
}

const NAMES: [&str; 16] = [
    "reserved",
    "connect",
    "connack",
    "publish",
    "puback",
    "pubrec",
    "pubrel",
    "pubcomp",
    "subscribe",
    "suback",
    "unsubscribe",
    "unsuback",
    "pingreq",
    "pingresp",
    "disconnect",
    "auth",
];

/// One control packet, and where it ends.
fn packet(
    unit: &mut UnitWriter<'_>,
    at: usize,
    five: &mut bool,
) -> Result<(NodeId, usize), NetError> {
    let first = unit.u8(at)?;
    let kind = first >> 4;
    if kind == 0 {
        return Err(NetError::Malformed("MQTT packet type 0".into()));
    }
    let byte = at..at + 1;
    let mut subfields = vec![unit.make_bit_field("packet_type", byte.clone(), bits(0, 4), kind)?];
    if kind == 3 {
        subfields.push(unit.make_bit_field("dup", byte.clone(), bits(4, 1), first >> 3 & 1)?);
        subfields.push(unit.make_bit_field("qos", byte.clone(), bits(5, 2), first >> 1 & 3)?);
        subfields.push(unit.make_bit_field("retain", byte.clone(), bits(7, 1), first & 1)?);
    } else {
        subfields.push(unit.make_bit_field("flags", byte.clone(), bits(4, 4), first & 0x0F)?);
    }
    let (length, start) = varint(unit, at + 1)?;
    let mut children = vec![
        packed(unit, "fixed_header", byte, first.into(), &subfields)?,
        unit.make_field("remaining_length", at + 1..start, length)?,
    ];
    let name = NAMES[usize::from(kind)];
    let end = start + length as usize;
    if end > unit.len() {
        if start < unit.len() {
            children.push(unit.make_payload(start..unit.len(), PayloadReason::Fragment, None)?);
        }
        let len = unit.len();
        return Ok((message(unit, name, at..len, &children)?, len));
    }
    let body = start..end;
    children.extend(crate::wire::or_bytes(unit, "body", body.clone(), |unit| {
        contents(unit, kind, first, body, five)
    })?);
    Ok((message(unit, name, at..end, &children)?, end))
}

fn message(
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
            ("language", FieldValue::Text("code:mqtt".into())),
        ],
        children,
    )
}

/// The variable header and payload of a packet of type `kind`.
fn contents(
    unit: &mut UnitWriter<'_>,
    kind: u8,
    first: u8,
    body: Range<usize>,
    five: &mut bool,
) -> Result<Vec<NodeId>, NetError> {
    let end = body.end;
    let mut at = body.start;
    let mut nodes = Vec::new();
    let props = |unit: &mut UnitWriter<'_>, at: usize, nodes: &mut Vec<NodeId>, five: bool| {
        if five {
            let (node, next) = properties(unit, at, end)?;
            nodes.push(node);
            Ok::<usize, NetError>(next)
        } else {
            Ok(at)
        }
    };
    match kind {
        1 => {
            let (name, next) = string(unit, "protocol_name", at, end, true)?;
            nodes.push(name);
            let (field, level) = number(unit, "protocol_level", next, 1)?;
            nodes.push(field);
            *five = level == 5;
            let flags = unit.u8(next + 1)?;
            let byte = next + 1..next + 2;
            let mut subfields = Vec::new();
            for (name, offset, width) in [
                ("username", 0, 1),
                ("password", 1, 1),
                ("will_retain", 2, 1),
                ("will_qos", 3, 2),
                ("will", 5, 1),
                ("clean_start", 6, 1),
                ("reserved", 7, 1),
            ] {
                let value = flags >> (8 - offset - width) & ((1 << width) - 1);
                subfields.push(unit.make_bit_field(
                    name,
                    byte.clone(),
                    bits(offset, width),
                    value,
                )?);
            }
            nodes.push(packed(
                unit,
                "connect_flags",
                byte,
                flags.into(),
                &subfields,
            )?);
            nodes.push(number(unit, "keep_alive", next + 2, 2)?.0);
            at = props(unit, next + 4, &mut nodes, *five)?;
            let (id, next) = string(unit, "client_id", at, end, true)?;
            nodes.push(id);
            at = next;
            if flags & 0x04 != 0 {
                at = props(unit, at, &mut nodes, *five)?;
                let (topic, next) = string(unit, "will_topic", at, end, true)?;
                let (payload, next) = string(unit, "will_payload", next, end, false)?;
                nodes.push(topic);
                nodes.push(payload);
                at = next;
            }
            for (bit, name, utf8) in [(0x80, "username", true), (0x40, "password", false)] {
                if flags & bit != 0 {
                    let (node, next) = string(unit, name, at, end, utf8)?;
                    nodes.push(node);
                    at = next;
                }
            }
        }
        2 => {
            nodes.push(number(unit, "acknowledge_flags", at, 1)?.0);
            nodes.push(number(unit, "return_code", at + 1, 1)?.0);
            at = props(unit, at + 2, &mut nodes, *five && end > at + 2)?;
        }
        3 => {
            let (topic, next) = string(unit, "topic_name", at, end, true)?;
            nodes.push(topic);
            at = next;
            if first >> 1 & 3 != 0 {
                nodes.push(number(unit, "packet_identifier", at, 2)?.0);
                at += 2;
            }
            at = props(unit, at, &mut nodes, *five)?;
            if at < end {
                nodes.push(unit.make_payload(at..end, PayloadReason::Data, None)?);
                at = end;
            }
        }
        4..=7 | 11 => {
            nodes.push(number(unit, "packet_identifier", at, 2)?.0);
            at += 2;
            if *five && at < end {
                if kind != 11 {
                    nodes.push(number(unit, "reason_code", at, 1)?.0);
                    at += 1;
                }
                if at < end {
                    at = props(unit, at, &mut nodes, true)?;
                }
            }
            while kind == 11 && at < end {
                nodes.push(number(unit, "reason_code", at, 1)?.0);
                at += 1;
            }
        }
        8 | 10 => {
            nodes.push(number(unit, "packet_identifier", at, 2)?.0);
            at = props(unit, at + 2, &mut nodes, *five)?;
            while at < end {
                let (filter, next) = string(unit, "topic_filter", at, end, true)?;
                nodes.push(filter);
                at = next;
                if kind == 8 {
                    nodes.push(number(unit, "subscription_options", at, 1)?.0);
                    at += 1;
                }
            }
        }
        9 => {
            nodes.push(number(unit, "packet_identifier", at, 2)?.0);
            at = props(unit, at + 2, &mut nodes, *five)?;
            while at < end {
                nodes.push(number(unit, "reason_code", at, 1)?.0);
                at += 1;
            }
        }
        12 | 13 => {}
        14 | 15 if at < end => {
            nodes.push(number(unit, "reason_code", at, 1)?.0);
            at = props(unit, at + 1, &mut nodes, at + 1 < end)?;
        }
        _ => {}
    }
    if at != end {
        if at > end {
            return Err(NetError::Malformed("an MQTT packet overruns".into()));
        }
        nodes.push(bytes(unit, "extra", at..end)?);
    }
    Ok(nodes)
}
