use crate::wire::number;
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// gRPC's length-prefixed messages (the gRPC over HTTP/2 specification):
/// each a compressed flag, a four-byte length and the message, which is
/// Protocol Buffers or whatever the content type names, and stays bytes.
/// HTTP/2 reads the DATA of a stream whose content type is
/// `application/grpc` as these; a message the bytes end inside is a
/// fragment.
pub struct Grpc;

impl Dissector for Grpc {
    fn protocol(&self) -> GrammarName {
        "grpc".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let len = unit.len();
        let nodes = messages(unit, 0..len)?;
        for node in nodes {
            unit.message(node);
        }
        Ok(Handoff::none())
    }
}

/// The length-prefixed messages in `range`.
pub(super) fn messages(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = Vec::new();
    let mut at = range.start;
    while at < range.end {
        if range.end - at < 5 {
            nodes.push(unit.make_payload(at..range.end, PayloadReason::Fragment, None)?);
            break;
        }
        let (flag, compressed) = number(unit, "compressed_flag", at, 1)?;
        if compressed > 1 {
            return Err(NetError::Malformed(format!(
                "gRPC compressed flag {compressed}"
            )));
        }
        let (length_field, length) = number(unit, "message_length", at + 1, 4)?;
        let start = at + 5;
        let whole = start + length as usize;
        let end = whole.min(range.end);
        let mut children = vec![flag, length_field];
        if start < end {
            let reason = if whole > range.end {
                PayloadReason::Fragment
            } else {
                PayloadReason::Data
            };
            children.push(unit.make_payload(start..end, reason, None)?);
        }
        nodes.push(unit.node(
            WireNode::Message,
            at..end,
            vec![
                ("name", FieldValue::Text("length_prefixed_message".into())),
                ("language", FieldValue::Text("code:grpc".into())),
            ],
            &children,
        )?);
        at = end;
    }
    Ok(nodes)
}
