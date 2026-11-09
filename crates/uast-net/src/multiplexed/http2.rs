use super::grpc::messages;
use super::hpack::Hpack;
use super::owed::Owed;
use crate::internet::bits;
use crate::wire::{bytes, each_message, group, number, packed, uint};
use crate::{BitRange, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use std::collections::HashMap;
use std::ops::Range;
use uast_core::{NodeId, WireNode};

/// The client connection preface (RFC 9113 §3.4).
pub(crate) const PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";

/// One direction of an HTTP/2 connection (RFC 9113), as the HTTP reader
/// reads it for version 2: the client's preface, then frames, each a
/// message — its length, type, flags and stream, then what it holds.
/// Header blocks are decoded with HPACK, each field line stating the header
/// it carries; DATA is kept as data, or read as gRPC's messages on a stream
/// whose content type is gRPC's; SETTINGS, PING, GOAWAY, RST_STREAM,
/// PRIORITY and WINDOW_UPDATE are read field by field. A frame the bytes
/// end inside keeps its rest as a fragment.
#[derive(Debug, Default)]
pub(crate) struct Http2 {
    hpack: Hpack,
    /// The gRPC streams, each with what a message cut by its last DATA
    /// frame still owes.
    grpc: HashMap<u32, Option<Owed>>,
    /// A header block goes on in CONTINUATION frames.
    continuing: bool,
}

impl Http2 {
    /// Reads every frame in the unit.
    pub(crate) fn read(unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut state = Self::default();
        let mut at = 0;
        if unit.bytes().starts_with(PREFACE) {
            let field = unit.make_field(
                "preface",
                0..PREFACE.len(),
                String::from_utf8_lossy(PREFACE).into_owned(),
            )?;
            let message = message(unit, "preface", 0..PREFACE.len(), &[field])?;
            unit.message(message);
            at = PREFACE.len();
        }
        let opening = at;
        each_message(unit, at, |unit, at| state.frame(unit, at, at == opening))
    }

    /// The frame at `at`, and where it ends. The first frame must hold at
    /// least its header; a frame type this reader does not know is an
    /// extension's, and its payload stays bytes.
    fn frame(
        &mut self,
        unit: &mut UnitWriter<'_>,
        at: usize,
        first: bool,
    ) -> Result<(NodeId, usize), NetError> {
        if unit.len() - at < 9 {
            if first {
                return Err(NetError::Truncated {
                    offset: at,
                    needed: 9,
                    available: unit.len() - at,
                });
            }
            let rest = unit.make_payload(at..unit.len(), PayloadReason::Fragment, None)?;
            return Ok((message(unit, "frame", at..unit.len(), &[rest])?, unit.len()));
        }
        let length = uint(unit, at, 3)? as usize;
        let kind = unit.u8(at + 3)?;
        let flags = unit.u8(at + 4)?;
        let word = uint(unit, at + 5, 4)?;
        let stream = (word & 0x7FFF_FFFF) as u32;
        let mut children = vec![
            unit.make_field("length", at..at + 3, length as u64)?,
            unit.make_field("type", at + 3..at + 4, kind)?,
            self.flags(unit, at + 4, kind, flags)?,
            stream_id(unit, "stream_identifier", at + 5)?,
        ];
        let start = at + 9;
        let end = start + length;
        let name = frame_name(kind);
        if end > unit.len() {
            children.push(unit.make_payload(start..unit.len(), PayloadReason::Fragment, None)?);
            if matches!(kind, 1 | 5 | 9) {
                self.hpack.lose();
            }
            return Ok((message(unit, name, at..unit.len(), &children)?, unit.len()));
        }
        if !self.continuing && kind == 9 || self.continuing && kind != 9 {
            return Err(NetError::Malformed(format!(
                "an HTTP/2 {name} frame at {at} where a header block goes on"
            )));
        }
        let body = start..end;
        let read = body.clone();
        let mark = unit.mark();
        let payload = self.payload(unit, kind, flags, stream, read);
        match payload {
            Ok(nodes) => children.extend(nodes),
            Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
            Err(_) => {
                unit.rollback(mark);
                if !body.is_empty() {
                    children.push(bytes(unit, "payload", body)?);
                }
            }
        }
        Ok((message(unit, name, at..end, &children)?, end))
    }

    /// The flags byte, with the flags this frame type defines.
    fn flags(
        &self,
        unit: &mut UnitWriter<'_>,
        at: usize,
        kind: u8,
        flags: u8,
    ) -> Result<NodeId, NetError> {
        let defined: &[(&str, u8)] = match kind {
            0 => &[("end_stream", 0x01), ("padded", 0x08)],
            1 => &[
                ("end_stream", 0x01),
                ("end_headers", 0x04),
                ("padded", 0x08),
                ("priority", 0x20),
            ],
            4 | 6 => &[("ack", 0x01)],
            5 => &[("end_headers", 0x04), ("padded", 0x08)],
            9 => &[("end_headers", 0x04)],
            _ => &[],
        };
        let mut subfields = Vec::new();
        for &(name, bit) in defined {
            let offset = 7 - bit.trailing_zeros();
            subfields.push(unit.make_bit_field(
                name,
                at..at + 1,
                bits(offset, 1),
                flags & bit != 0,
            )?);
        }
        packed(unit, "flags", at..at + 1, flags.into(), &subfields)
    }

    /// What a frame holds, which must fill `body`.
    fn payload(
        &mut self,
        unit: &mut UnitWriter<'_>,
        kind: u8,
        flags: u8,
        stream: u32,
        body: Range<usize>,
    ) -> Result<Vec<NodeId>, NetError> {
        let mut nodes = Vec::new();
        // DATA, HEADERS and PUSH_PROMISE may be padded.
        let (inner, padding) = if matches!(kind, 0 | 1 | 5) && flags & 0x08 != 0 {
            let (field, pad) = number(unit, "pad_length", body.start, 1)?;
            nodes.push(field);
            let pad = pad as usize;
            if pad >= body.len() {
                return Err(NetError::Malformed(format!(
                    "padding of {pad} fills its frame"
                )));
            }
            (body.start + 1..body.end - pad, body.end - pad..body.end)
        } else {
            (body.clone(), body.end..body.end)
        };
        let mut at = inner.start;
        match kind {
            0 => {
                if !inner.is_empty() {
                    if let Some(owed) = self.grpc.get_mut(&stream) {
                        nodes.extend(messages(unit, inner.clone(), owed)?);
                    } else {
                        nodes.push(unit.make_payload(inner.clone(), PayloadReason::Data, None)?);
                    }
                }
                at = inner.end;
            }
            1 | 5 => {
                if kind == 1 && flags & 0x20 != 0 {
                    nodes.push(dependency(unit, at)?);
                    nodes.push(number(unit, "weight", at + 4, 1)?.0);
                    at += 5;
                }
                if kind == 5 {
                    nodes.push(stream_id(unit, "promised_stream_id", at)?);
                    at += 4;
                }
                nodes.extend(self.headers(unit, stream, flags, at..inner.end)?);
                at = inner.end;
            }
            2 => {
                nodes.push(dependency(unit, at)?);
                nodes.push(number(unit, "weight", at + 4, 1)?.0);
                at += 5;
            }
            3 => {
                nodes.push(number(unit, "error_code", at, 4)?.0);
                at += 4;
            }
            4 => {
                while at < inner.end {
                    let identifier = number(unit, "identifier", at, 2)?.0;
                    let value = number(unit, "value", at + 2, 4)?.0;
                    nodes.push(group(unit, "setting", at..at + 6, &[identifier, value])?);
                    at += 6;
                }
            }
            6 => {
                nodes.push(bytes(unit, "opaque_data", at..at + 8)?);
                at += 8;
            }
            7 => {
                nodes.push(stream_id(unit, "last_stream_id", at)?);
                nodes.push(number(unit, "error_code", at + 4, 4)?.0);
                at += 8;
                if at < inner.end {
                    nodes.push(bytes(unit, "additional_debug_data", at..inner.end)?);
                    at = inner.end;
                }
            }
            8 => {
                let word = uint(unit, at, 4)?;
                let reserved =
                    unit.make_bit_field("reserved", at..at + 4, bits(0, 1), word >> 31)?;
                let increment = unit.make_bit_field(
                    "window_size_increment",
                    at..at + 4,
                    bits(1, 31),
                    word & 0x7FFF_FFFF,
                )?;
                nodes.push(packed(
                    unit,
                    "window_update",
                    at..at + 4,
                    word,
                    &[reserved, increment],
                )?);
                at += 4;
            }
            9 => {
                nodes.extend(self.headers(unit, stream, flags, at..inner.end)?);
                at = inner.end;
            }
            _ => {
                if !inner.is_empty() {
                    nodes.push(bytes(unit, "payload", inner.clone())?);
                }
                at = inner.end;
            }
        }
        if at != inner.end {
            return Err(NetError::Malformed(format!(
                "an HTTP/2 frame's payload ends at {at}, and its length says {}",
                inner.end
            )));
        }
        if !padding.is_empty() {
            nodes.push(bytes(unit, "padding", padding)?);
        }
        Ok(nodes)
    }

    /// A header block fragment: decoded when it is a whole block, and kept
    /// as bytes when the block goes on in CONTINUATION frames.
    fn headers(
        &mut self,
        unit: &mut UnitWriter<'_>,
        stream: u32,
        flags: u8,
        range: Range<usize>,
    ) -> Result<Vec<NodeId>, NetError> {
        let whole = !self.continuing && flags & 0x04 != 0;
        self.continuing = flags & 0x04 == 0;
        if !whole {
            self.hpack.lose();
            if range.is_empty() {
                return Ok(Vec::new());
            }
            return Ok(vec![bytes(unit, "header_block_fragment", range)?]);
        }
        let mark = unit.mark();
        match self.hpack.block(unit, range.clone()) {
            Ok((lines, headers)) => {
                let grpc = headers.iter().any(|(name, value)| {
                    name == "content-type" && value.starts_with("application/grpc")
                });
                if grpc {
                    self.grpc.entry(stream).or_insert(None);
                }
                Ok(vec![group(unit, "header_block", range, &lines)?])
            }
            Err(NetError::Tree(error)) => Err(NetError::Tree(error)),
            Err(_) => {
                unit.rollback(mark);
                if range.is_empty() {
                    return Ok(Vec::new());
                }
                Ok(vec![bytes(unit, "header_block_fragment", range)?])
            }
        }
    }
}

/// A frame as a message.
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
            ("language", FieldValue::Text("code:http@2".into())),
        ],
        children,
    )
}

/// A reserved bit and a 31-bit stream identifier.
fn stream_id(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<NodeId, NetError> {
    reserved_word(unit, name, at, "reserved", "stream_id")
}

/// An exclusive flag and the stream a stream depends on.
fn dependency(unit: &mut UnitWriter<'_>, at: usize) -> Result<NodeId, NetError> {
    reserved_word(unit, "stream_dependency", at, "exclusive", "stream_id")
}

fn reserved_word(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    top: &str,
    rest: &str,
) -> Result<NodeId, NetError> {
    let word = uint(unit, at, 4)?;
    let high = unit.make_bit_field(top, at..at + 4, bits(0, 1), word >> 31)?;
    let low = unit.make_bit_field(
        rest,
        at..at + 4,
        BitRange::new(1, 31).expect("in range"),
        word & 0x7FFF_FFFF,
    )?;
    packed(unit, name, at..at + 4, word, &[high, low])
}

/// A frame type's name (RFC 9113 §6).
fn frame_name(kind: u8) -> &'static str {
    match kind {
        0 => "data",
        1 => "headers",
        2 => "priority",
        3 => "rst_stream",
        4 => "settings",
        5 => "push_promise",
        6 => "ping",
        7 => "goaway",
        8 => "window_update",
        9 => "continuation",
        _ => "frame",
    }
}
