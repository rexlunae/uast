use super::owed::Owed;
use crate::wire::number;
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// gRPC's length-prefixed messages (the gRPC over HTTP/2 specification):
/// each a compressed flag, a four-byte length and the message, which is
/// Protocol Buffers or whatever the content type names, and stays bytes.
/// HTTP/2 reads the DATA of a stream whose content type is
/// `application/grpc` as these, carrying a message one frame ends inside
/// on into the next; a message the bytes end inside is a fragment.
pub struct Grpc;

impl Dissector for Grpc {
    fn protocol(&self) -> GrammarName {
        "grpc".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let len = unit.len();
        let nodes = messages(unit, 0..len, &mut None)?;
        for node in nodes {
            unit.message(node);
        }
        Ok(Handoff::none())
    }
}

/// The length-prefixed messages in `range`. A message the range ends
/// inside is kept as a fragment and what it still owes goes in `owed`,
/// which the next range of the same stream pays first.
pub(super) fn messages(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
    owed: &mut Option<Owed>,
) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = Vec::new();
    let mut at = range.start;
    match owed.take() {
        None => {}
        Some(Owed::Body(left)) => {
            let end = (at + left).min(range.end);
            nodes.push(unit.make_payload(at..end, PayloadReason::Fragment, None)?);
            if at + left > range.end {
                *owed = Some(Owed::Body(at + left - range.end));
            }
            at = end;
        }
        Some(Owed::Prefix(mut prefix)) => {
            let end = (at + 5 - prefix.len()).min(range.end);
            prefix.extend_from_slice(&unit.bytes()[at..end]);
            nodes.push(unit.make_payload(at..end, PayloadReason::Fragment, None)?);
            at = end;
            if prefix.len() < 5 {
                *owed = Some(Owed::Prefix(prefix));
            } else {
                if prefix[0] > 1 {
                    return Err(NetError::Malformed(format!(
                        "gRPC compressed flag {}",
                        prefix[0]
                    )));
                }
                let length = u32::from_be_bytes([prefix[1], prefix[2], prefix[3], prefix[4]]);
                let left = length as usize;
                let end = (at + left).min(range.end);
                if at < end {
                    nodes.push(unit.make_payload(at..end, PayloadReason::Fragment, None)?);
                }
                if at + left > range.end {
                    *owed = Some(Owed::Body(at + left - range.end));
                }
                at = end;
            }
        }
    }
    while at < range.end {
        if range.end - at < 5 {
            nodes.push(unit.make_payload(at..range.end, PayloadReason::Fragment, None)?);
            *owed = Some(Owed::Prefix(unit.bytes()[at..range.end].to_vec()));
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
        if whole > range.end {
            *owed = Some(Owed::Body(whole - range.end));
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
