//! Text protocols: messages whose every byte is in a token, with start
//! lines, header fields and framed bodies.

mod framing;
mod header_block;
mod http;
mod http_family;
mod imf;
mod line;
mod line_protocol;
mod line_style;
mod opaque_service;
mod telnet;
mod time;

#[cfg(test)]
mod tests;

pub use http::Http;
pub use imf::Imf;
pub use line_protocol::LineProtocol;
pub use opaque_service::OpaqueService;
pub use telnet::Telnet;
pub use time::Time;

pub(crate) use header_block::HeaderBlock;
pub(crate) use line::Line;

use crate::{DissectorTable, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{NodeId, TokenKind, WireNode};

/// Registers every text-protocol reader.
pub(crate) fn register(table: &mut DissectorTable) {
    for reader in [Http::hypertext(), Http::rtsp(), Http::sip()] {
        table.register(reader);
    }
    table.register(Imf);
    for reader in LineProtocol::all() {
        table.register(reader);
    }
    for reader in OpaqueService::all() {
        table.register(reader);
    }
    table.register(Telnet);
    table.register(Time);
}

/// The tokens of `range`: runs of ASCII letters and digits are words (digits
/// alone are numbers), runs of spaces, tabs and line ends are whitespace,
/// runs of bytes outside ASCII are `other`, and any other byte is a symbol.
pub(crate) fn tokens(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let bytes = unit.slice(range.clone())?;
    let class = |byte: u8| -> u8 {
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => 0,
            b'0'..=b'9' => 1,
            b'a'..=b'z' | b'A'..=b'Z' => 2,
            0x80..=0xFF => 3,
            _ => 4,
        }
    };
    let mut nodes = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let first = class(bytes[start]);
        let mut end = start + 1;
        if first != 4 {
            while end < bytes.len() {
                let next = class(bytes[end]);
                let joins = match first {
                    1 | 2 => next == 1 || next == 2,
                    _ => next == first,
                };
                if !joins {
                    break;
                }
                end += 1;
            }
        }
        let run = &bytes[start..end];
        let kind = match first {
            0 => TokenKind::Whitespace,
            1 | 2 if run.iter().all(u8::is_ascii_digit) => TokenKind::Number,
            1 | 2 => TokenKind::Word,
            3 => TokenKind::Other,
            _ => TokenKind::Symbol,
        };
        let at = range.start;
        nodes.push(unit.token(kind, at + start..at + end)?);
        start = end;
    }
    Ok(nodes)
}

/// A node of `kind` over a line, its tokens as children.
pub(crate) fn line_node(
    unit: &mut UnitWriter<'_>,
    kind: WireNode,
    line: &Line,
    facts: Vec<(&str, crate::FieldValue)>,
) -> Result<NodeId, NetError> {
    let children = tokens(unit, line.whole())?;
    unit.node(kind, line.whole(), facts, &children)
}

/// Bytes as text, with anything that is not UTF-8 replaced.
pub(crate) fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Header fields from `at` to the blank line that ends them, folded lines
/// included, as `HeaderField` nodes with a `name` and a `value`.
pub(crate) fn header_fields(
    unit: &mut UnitWriter<'_>,
    mut at: usize,
) -> Result<HeaderBlock, NetError> {
    let bytes = unit.bytes();
    let mut nodes = Vec::new();
    let mut fields = Vec::new();
    loop {
        let line = Line::at(bytes, at).ok_or(NetError::Truncated {
            offset: at,
            needed: 1,
            available: bytes.len().saturating_sub(at),
        })?;
        if line.is_blank() {
            nodes.extend(tokens(unit, line.whole())?);
            return Ok(HeaderBlock {
                nodes,
                fields,
                end: line.next,
            });
        }
        // Folded continuation lines begin with a space or a tab.
        let mut end = line.clone();
        while let Some(next) = Line::at(bytes, end.next)
            && matches!(bytes.get(next.text.start), Some(b' ' | b'\t'))
            && !next.is_blank()
        {
            end = next;
        }
        let whole = line.text.start..end.next;
        let raw = &bytes[line.text.start..end.text.end];
        let colon = raw
            .iter()
            .position(|&byte| byte == b':')
            .ok_or_else(|| NetError::Malformed(format!("header line at {at} has no colon")))?;
        let name = text(&raw[..colon]);
        if name.is_empty() || name.contains([' ', '\t']) {
            return Err(NetError::Malformed(format!("header name {name:?} at {at}")));
        }
        let value = text(&raw[colon + 1..])
            .split(['\r', '\n'])
            .map(str::trim)
            .filter(|piece| !piece.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let children = tokens(unit, whole.clone())?;
        nodes.push(unit.node(
            WireNode::HeaderField,
            whole,
            vec![
                ("name", crate::FieldValue::Text(name.clone())),
                ("value", crate::FieldValue::Text(value.clone())),
            ],
            &children,
        )?);
        fields.push((name, value));
        at = end.next;
    }
}
