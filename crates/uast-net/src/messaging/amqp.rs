use crate::wire::{bytes, each_message, number, text};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// AMQP 0-9-1 and 1.0, told apart by the protocol header that opens a
/// connection.
///
/// AMQP 0-9-1's frames are each a message: a type, channel and size, then
/// a method's class and method, named (`basic.publish`), and its arguments
/// as bytes; a content header's class, weight, body size and property
/// flags; a body, kept as data; or a heartbeat, ended by 0xCE. AMQP 1.0's
/// frames are a size, data offset, type and channel, then the performative
/// named by its descriptor (`open`, `transfer`) and the rest as bytes, or a
/// SASL frame's. Bytes that open with no header are read as frames of the
/// version the unit is said to be, or of 0-9-1.
pub struct Amqp;

impl Dissector for Amqp {
    fn protocol(&self) -> GrammarName {
        "amqp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut at = 0;
        let mut one = unit
            .version()
            .is_some_and(|version| version.as_str() == "1.0");
        if unit.bytes().starts_with(b"AMQP") && unit.len() >= 8 {
            one = unit.u8(5)? == 1;
            let children = [
                text(unit, "protocol", 0..4)?,
                number(unit, "protocol_id", 4, 1)?.0,
                number(unit, "major", 5, 1)?.0,
                number(unit, "minor", 6, 1)?.0,
                number(unit, "revision", 7, 1)?.0,
            ];
            let node = message(
                unit,
                "protocol_header",
                if one { "1.0" } else { "0-9-1" },
                0..8,
                &children,
            )?;
            unit.message(node);
            at = 8;
        }
        if one {
            each_message(unit, at, frame_1_0)
        } else {
            each_message(unit, at, frame_0_9_1)
        }
    }
}

fn message(
    unit: &mut UnitWriter<'_>,
    name: &str,
    version: &str,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    unit.node(
        WireNode::Message,
        range,
        vec![
            ("name", FieldValue::Text(name.into())),
            ("language", FieldValue::Text(format!("code:amqp@{version}"))),
        ],
        children,
    )
}

/// The name of 0-9-1's method `method` of class `class`.
fn method_name(class: u16, method: u16) -> Option<&'static str> {
    Some(match (class, method) {
        (10, 10) => "connection.start",
        (10, 11) => "connection.start-ok",
        (10, 20) => "connection.secure",
        (10, 21) => "connection.secure-ok",
        (10, 30) => "connection.tune",
        (10, 31) => "connection.tune-ok",
        (10, 40) => "connection.open",
        (10, 41) => "connection.open-ok",
        (10, 50) => "connection.close",
        (10, 51) => "connection.close-ok",
        (20, 10) => "channel.open",
        (20, 11) => "channel.open-ok",
        (20, 20) => "channel.flow",
        (20, 21) => "channel.flow-ok",
        (20, 40) => "channel.close",
        (20, 41) => "channel.close-ok",
        (40, 10) => "exchange.declare",
        (40, 11) => "exchange.declare-ok",
        (40, 20) => "exchange.delete",
        (40, 21) => "exchange.delete-ok",
        (50, 10) => "queue.declare",
        (50, 11) => "queue.declare-ok",
        (50, 20) => "queue.bind",
        (50, 21) => "queue.bind-ok",
        (50, 30) => "queue.purge",
        (50, 31) => "queue.purge-ok",
        (50, 40) => "queue.delete",
        (50, 41) => "queue.delete-ok",
        (50, 50) => "queue.unbind",
        (50, 51) => "queue.unbind-ok",
        (60, 10) => "basic.qos",
        (60, 11) => "basic.qos-ok",
        (60, 20) => "basic.consume",
        (60, 21) => "basic.consume-ok",
        (60, 30) => "basic.cancel",
        (60, 31) => "basic.cancel-ok",
        (60, 40) => "basic.publish",
        (60, 50) => "basic.return",
        (60, 60) => "basic.deliver",
        (60, 70) => "basic.get",
        (60, 71) => "basic.get-ok",
        (60, 72) => "basic.get-empty",
        (60, 80) => "basic.ack",
        (60, 90) => "basic.reject",
        (60, 120) => "basic.nack",
        (90, 10) => "tx.select",
        (90, 11) => "tx.select-ok",
        (90, 20) => "tx.commit",
        (90, 21) => "tx.commit-ok",
        (90, 30) => "tx.rollback",
        (90, 31) => "tx.rollback-ok",
        (85, 10) => "confirm.select",
        (85, 11) => "confirm.select-ok",
        _ => return None,
    })
}

/// One 0-9-1 frame, and where it ends.
fn frame_0_9_1(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let kind = unit.u8(at)?;
    if !matches!(kind, 1 | 2 | 3 | 8) {
        return Err(NetError::Malformed(format!("AMQP frame type {kind}")));
    }
    let size = unit.u32(at + 3)? as usize;
    let mut children = vec![
        number(unit, "type", at, 1)?.0,
        number(unit, "channel", at + 1, 2)?.0,
        number(unit, "size", at + 3, 4)?.0,
    ];
    let start = at + 7;
    let end = start + size + 1;
    let mut name = match kind {
        1 => "method",
        2 => "content_header",
        3 => "content_body",
        _ => "heartbeat",
    };
    if end > unit.len() {
        if start < unit.len() {
            children.push(unit.make_payload(start..unit.len(), PayloadReason::Fragment, None)?);
        }
        let len = unit.len();
        return Ok((message(unit, name, "0-9-1", at..len, &children)?, len));
    }
    if unit.u8(end - 1)? != 0xCE {
        return Err(NetError::Malformed(
            "an AMQP frame without its end byte".into(),
        ));
    }
    let payload = start..end - 1;
    match kind {
        1 => {
            let class = unit.u16(start)?;
            let method = unit.u16(start + 2)?;
            name = method_name(class, method).unwrap_or("method");
            children.push(number(unit, "class_id", start, 2)?.0);
            children.push(number(unit, "method_id", start + 2, 2)?.0);
            if start + 4 < payload.end {
                children.push(bytes(unit, "arguments", start + 4..payload.end)?);
            }
        }
        2 => {
            children.push(number(unit, "class_id", start, 2)?.0);
            children.push(number(unit, "weight", start + 2, 2)?.0);
            children.push(number(unit, "body_size", start + 4, 8)?.0);
            children.push(number(unit, "property_flags", start + 12, 2)?.0);
            if start + 14 < payload.end {
                children.push(bytes(unit, "properties", start + 14..payload.end)?);
            }
        }
        3 if !payload.is_empty() => {
            children.push(unit.make_payload(payload.clone(), PayloadReason::Data, None)?);
        }
        _ => {}
    }
    children.push(number(unit, "frame_end", end - 1, 1)?.0);
    Ok((message(unit, name, "0-9-1", at..end, &children)?, end))
}

/// One 1.0 frame, and where it ends.
fn frame_1_0(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let size = unit.u32(at)? as usize;
    let offset = usize::from(unit.u8(at + 4)?) * 4;
    let kind = unit.u8(at + 5)?;
    if size < 8 || offset < 8 || offset > size || kind > 1 {
        return Err(NetError::Malformed("an AMQP 1.0 frame header".into()));
    }
    let mut children = vec![
        number(unit, "size", at, 4)?.0,
        number(unit, "doff", at + 4, 1)?.0,
        number(unit, "type", at + 5, 1)?.0,
        number(unit, "channel", at + 6, 2)?.0,
    ];
    let end = at + size;
    if end > unit.len() {
        children.push(unit.make_payload(at + 8..unit.len(), PayloadReason::Fragment, None)?);
        let len = unit.len();
        return Ok((message(unit, "frame", "1.0", at..len, &children)?, len));
    }
    if offset > 8 {
        children.push(bytes(unit, "extended_header", at + 8..at + offset)?);
    }
    let body = at + offset..end;
    let mut name = "empty";
    if !body.is_empty() {
        // A described type: 0x00, then the descriptor as a small ulong.
        let code = match unit.bytes().get(body.start..body.start + 3) {
            Some(&[0x00, 0x53, code]) => Some(code),
            _ => None,
        };
        name = code
            .and_then(|code| {
                Some(match (kind, code) {
                    (0, 0x10) => "open",
                    (0, 0x11) => "begin",
                    (0, 0x12) => "attach",
                    (0, 0x13) => "flow",
                    (0, 0x14) => "transfer",
                    (0, 0x15) => "disposition",
                    (0, 0x16) => "detach",
                    (0, 0x17) => "end",
                    (0, 0x18) => "close",
                    (1, 0x40) => "sasl-mechanisms",
                    (1, 0x41) => "sasl-init",
                    (1, 0x42) => "sasl-challenge",
                    (1, 0x43) => "sasl-response",
                    (1, 0x44) => "sasl-outcome",
                    _ => return None,
                })
            })
            .unwrap_or("frame");
        if let Some(code) = code {
            children.push(bytes(unit, "constructor", body.start..body.start + 2)?);
            children.push(unit.make_field("descriptor", body.start + 2..body.start + 3, code)?);
            if body.start + 3 < end {
                children.push(bytes(unit, "performative", body.start + 3..end)?);
            }
        } else {
            children.push(bytes(unit, "body", body)?);
        }
    }
    Ok((message(unit, name, "1.0", at..end, &children)?, end))
}
