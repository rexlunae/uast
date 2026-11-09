use crate::internet::bits;
use crate::wire::{bytes, each_message, group, number, packed, text};
use crate::{Dissector, FieldValue, Handoff, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// RTCP (RFC 3550), whose compound packets hold several, each a message:
/// its version, padding, count and type, its length in words, then a
/// sender report's sender information, a sender or receiver report's
/// report blocks, a source description's chunks and items, a goodbye's
/// sources and reason, an application packet's name and data; feedback
/// (RFC 4585) and extended reports (RFC 3611) keep their bodies as bytes.
pub struct Rtcp;

impl Dissector for Rtcp {
    fn protocol(&self) -> GrammarName {
        "rtcp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        each_message(unit, 0, packet)
    }
}

fn packet(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let first = unit.u8(at)?;
    let kind = unit.u8(at + 1)?;
    if first >> 6 != 2 || !(192..=223).contains(&kind) {
        return Err(NetError::Malformed(format!(
            "no RTCP packet at {at} (version {}, type {kind})",
            first >> 6
        )));
    }
    let length = usize::from(unit.u16(at + 2)?);
    let end = at + 4 + length * 4;
    unit.slice(at..end)?;
    let byte = at..at + 1;
    let count = usize::from(first & 0x1F);
    let subfields = [
        unit.make_bit_field("version", byte.clone(), bits(0, 2), first >> 6)?,
        unit.make_bit_field("padding", byte.clone(), bits(2, 1), first >> 5 & 1)?,
        unit.make_bit_field("count", byte.clone(), bits(3, 5), first & 0x1F)?,
    ];
    let mut children = vec![
        packed(unit, "header", byte, first.into(), &subfields)?,
        number(unit, "packet_type", at + 1, 1)?.0,
        number(unit, "length", at + 2, 2)?.0,
    ];
    let mut body_end = end;
    if first & 0x20 != 0 {
        let pad = usize::from(unit.u8(end - 1)?);
        if pad == 0 || at + 4 + pad > end {
            return Err(NetError::Malformed(format!("RTCP padding of {pad}")));
        }
        body_end = end - pad;
    }
    let body = at + 4..body_end;
    children.extend(crate::wire::or_bytes(unit, "body", body.clone(), |unit| {
        contents(unit, kind, count, body)
    })?);
    if body_end < end {
        children.push(bytes(unit, "padding", body_end..end)?);
    }
    let name = match kind {
        200 => "sender_report",
        201 => "receiver_report",
        202 => "source_description",
        203 => "goodbye",
        204 => "application",
        205 => "transport_feedback",
        206 => "payload_feedback",
        207 => "extended_report",
        _ => "packet",
    };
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
            ("language", FieldValue::Text("code:rtcp".into())),
        ],
        children,
    )
}

fn contents(
    unit: &mut UnitWriter<'_>,
    kind: u8,
    count: usize,
    body: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = Vec::new();
    let mut at = body.start;
    match kind {
        200 | 201 => {
            nodes.push(number(unit, "ssrc", at, 4)?.0);
            at += 4;
            if kind == 200 {
                nodes.push(number(unit, "ntp_timestamp", at, 8)?.0);
                nodes.push(number(unit, "rtp_timestamp", at + 8, 4)?.0);
                nodes.push(number(unit, "sender_packet_count", at + 12, 4)?.0);
                nodes.push(number(unit, "sender_octet_count", at + 16, 4)?.0);
                at += 20;
            }
            for _ in 0..count {
                let children = [
                    number(unit, "ssrc", at, 4)?.0,
                    number(unit, "fraction_lost", at + 4, 1)?.0,
                    lost(unit, at + 5)?,
                    number(unit, "highest_sequence", at + 8, 4)?.0,
                    number(unit, "jitter", at + 12, 4)?.0,
                    number(unit, "last_sr", at + 16, 4)?.0,
                    number(unit, "delay_since_last_sr", at + 20, 4)?.0,
                ];
                nodes.push(group(unit, "report_block", at..at + 24, &children)?);
                at += 24;
            }
        }
        202 => {
            for _ in 0..count {
                let start = at;
                let mut children = vec![number(unit, "ssrc", at, 4)?.0];
                at += 4;
                loop {
                    let item = unit.u8(at)?;
                    if item == 0 {
                        // The chunk's items end with a zero and pad to a word.
                        let end = (at + 1 - body.start).next_multiple_of(4) + body.start;
                        children.push(bytes(unit, "end", at..end)?);
                        at = end;
                        break;
                    }
                    let size = usize::from(unit.u8(at + 1)?);
                    let fields = [
                        number(unit, "item_type", at, 1)?.0,
                        number(unit, "item_length", at + 1, 1)?.0,
                        text(unit, "item_text", at + 2..at + 2 + size)?,
                    ];
                    children.push(group(unit, "item", at..at + 2 + size, &fields)?);
                    at += 2 + size;
                }
                nodes.push(group(unit, "chunk", start..at, &children)?);
            }
        }
        203 => {
            for _ in 0..count {
                nodes.push(number(unit, "ssrc", at, 4)?.0);
                at += 4;
            }
            if at < body.end {
                let size = usize::from(unit.u8(at)?);
                nodes.push(number(unit, "reason_length", at, 1)?.0);
                nodes.push(text(unit, "reason", at + 1..at + 1 + size)?);
                at += 1 + size;
            }
        }
        204 => {
            nodes.push(number(unit, "ssrc", at, 4)?.0);
            nodes.push(text(unit, "name", at + 4..at + 8)?);
            at += 8;
        }
        _ => {}
    }
    if at > body.end {
        return Err(NetError::Malformed("an RTCP packet overruns".into()));
    }
    if at < body.end {
        nodes.push(bytes(unit, "data", at..body.end)?);
    }
    Ok(nodes)
}

/// The cumulative number of packets lost: a signed 24-bit count, negative
/// when duplicates outnumber losses.
fn lost(unit: &mut UnitWriter<'_>, at: usize) -> Result<NodeId, NetError> {
    let raw = crate::wire::uint(unit, at, 3)? as i64;
    let value = if raw & 0x80_0000 != 0 {
        raw - 0x100_0000
    } else {
        raw
    };
    unit.make_field("cumulative_lost", at..at + 3, FieldValue::Signed(value))
}
