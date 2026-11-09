use super::codes::varint;
use super::qpack::field_section;
use crate::wire::{bytes, each_message, group};
use crate::{FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::{NodeId, WireNode};

/// One HTTP/3 stream (RFC 9114), as the HTTP reader reads it for version 3:
/// frames, each a message — a type and a length, both variable-length
/// integers, then what it holds. HEADERS and PUSH_PROMISE carry QPACK field
/// sections; DATA is kept as data; SETTINGS, GOAWAY, CANCEL_PUSH and
/// MAX_PUSH_ID are read. A control stream opens with its stream type and a
/// SETTINGS frame, and a QPACK encoder or decoder stream with its type and
/// instructions, which stay bytes. A frame the bytes end inside keeps its
/// rest as a fragment.
pub(crate) fn read(unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
    let len = unit.len();
    let mut at = 0;
    let opening = unit.bytes();
    match (opening.first(), opening.get(1)) {
        // A control stream, then its SETTINGS.
        (Some(0x00), Some(0x04)) => {
            let field = unit.make_field("stream_type", 0..1, 0u8)?;
            let node = message(unit, "control_stream", 0..1, &[field])?;
            unit.message(node);
            at = 1;
        }
        // A QPACK encoder or decoder stream.
        (Some(&kind @ (0x02 | 0x03)), _) => {
            let mut children = vec![unit.make_field("stream_type", 0..1, kind)?];
            if len > 1 {
                children.push(bytes(unit, "instructions", 1..len)?);
            }
            let name = if kind == 2 {
                "qpack_encoder_stream"
            } else {
                "qpack_decoder_stream"
            };
            let node = message(unit, name, 0..len, &children)?;
            unit.message(node);
            return Ok(Handoff::none());
        }
        _ => {}
    }
    each_message(unit, at, frame)
}

/// The frame at `at`, and where it ends.
fn frame(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let len = unit.len();
    let (kind, next) = varint(unit, at, len)?;
    let (length, start) = varint(unit, next, len)?;
    let mut children = vec![
        unit.make_field("type", at..next, kind)?,
        unit.make_field("length", next..start, length)?,
    ];
    let name = frame_name(kind);
    let whole = start.saturating_add(length as usize);
    if whole > len {
        children.push(unit.make_payload(start..len, PayloadReason::Fragment, None)?);
        return Ok((message(unit, name, at..len, &children)?, len));
    }
    let body = start..whole;
    let mark = unit.mark();
    match payload(unit, kind, body.clone()) {
        Ok(nodes) => children.extend(nodes),
        Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
        Err(_) => {
            unit.rollback(mark);
            if !body.is_empty() {
                children.push(bytes(unit, "payload", body)?);
            }
        }
    }
    Ok((message(unit, name, at..whole, &children)?, whole))
}

/// What a frame holds, which must fill `body`.
fn payload(
    unit: &mut UnitWriter<'_>,
    kind: u64,
    body: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    if body.is_empty() {
        return Ok(Vec::new());
    }
    let mut nodes = Vec::new();
    let mut at = body.start;
    match kind {
        0 => {
            nodes.push(unit.make_payload(body.clone(), PayloadReason::Data, None)?);
            at = body.end;
        }
        1 => {
            nodes.push(group_section(unit, body.clone())?);
            at = body.end;
        }
        5 => {
            let (id, next) = varint(unit, at, body.end)?;
            nodes.push(unit.make_field("push_id", at..next, id)?);
            nodes.push(group_section(unit, next..body.end)?);
            at = body.end;
        }
        3 | 7 | 13 => {
            let name = if kind == 7 { "stream_id" } else { "push_id" };
            let (id, next) = varint(unit, at, body.end)?;
            nodes.push(unit.make_field(name, at..next, id)?);
            at = next;
        }
        4 => {
            while at < body.end {
                let (identifier, next) = varint(unit, at, body.end)?;
                let (value, end) = varint(unit, next, body.end)?;
                let children = [
                    unit.make_field("identifier", at..next, identifier)?,
                    unit.make_field("value", next..end, value)?,
                ];
                nodes.push(group(unit, "setting", at..end, &children)?);
                at = end;
            }
        }
        _ => {
            nodes.push(bytes(unit, "payload", body.clone())?);
            at = body.end;
        }
    }
    if at != body.end {
        return Err(NetError::Malformed(format!(
            "an HTTP/3 frame's payload ends at {at}, and its length says {}",
            body.end
        )));
    }
    Ok(nodes)
}

fn group_section(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<NodeId, NetError> {
    let lines = field_section(unit, range.clone())?;
    group(unit, "field_section", range, &lines)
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
            ("name", FieldValue::Text(name.to_string())),
            ("language", FieldValue::Text("code:http@3".into())),
        ],
        children,
    )
}

/// A frame type's name (RFC 9114 §7.2); reserved types (0x1f × N + 0x21)
/// exercise extensibility.
fn frame_name(kind: u64) -> &'static str {
    match kind {
        0 => "data",
        1 => "headers",
        3 => "cancel_push",
        4 => "settings",
        5 => "push_promise",
        7 => "goaway",
        13 => "max_push_id",
        kind if kind >= 0x21 && (kind - 0x21).is_multiple_of(0x1F) => "reserved",
        _ => "frame",
    }
}
