use super::handshake::messages;
use super::tls::content_name;
use super::versions::{language, version_text};
use super::wire::{bytes, number, packed, uint};
use crate::internet::bits;
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::{GrammarName, NodeId, WireNode};

/// DTLS 1.0, 1.2 and 1.3 (RFC 4347, 6347, 9147): TLS over datagrams.
///
/// Each record in a datagram is a message: its content type, version,
/// epoch, 48-bit sequence number and length, then what it holds. Records of
/// epoch 0 are in the clear, and their handshake messages are read as TLS's
/// are, with the message sequence number and fragment offset and length
/// DTLS adds; a message split across records keeps each piece as a
/// fragment. Records of a later epoch are sealed. A DTLS 1.3 record with
/// the unified header (its first three bits 001) is always sealed; its
/// header says whether a connection id, a 16-bit sequence number and a
/// length follow, and a connection id, whose length only the handshake
/// says, leaves the rest of the datagram sealed.
pub struct Dtls;

impl Dissector for Dtls {
    fn protocol(&self) -> GrammarName {
        "dtls".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut at = 0;
        while at < unit.len() {
            let mark = unit.mark();
            let first = unit.u8(at)?;
            let read = if first & 0xE0 == 0x20 {
                unified(unit, at, first)
            } else {
                record(unit, at)
            };
            match read {
                Ok((message, end)) => {
                    unit.message(message);
                    at = end;
                }
                Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
                Err(refusal) if at == 0 => return Err(refusal),
                Err(_) => {
                    unit.rollback(mark);
                    return Ok(Handoff::opaque(at..unit.len(), PayloadReason::Malformed));
                }
            }
        }
        Ok(Handoff::none())
    }
}

/// A record with the full header DTLS 1.0 and 1.2 use, and DTLS 1.3 uses
/// for records in the clear.
fn record(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let (kind_field, kind) = number(unit, "content_type", at, 1)?;
    let version = uint(unit, at + 1, 2)? as u16;
    let (epoch_field, epoch) = number(unit, "epoch", at + 3, 2)?;
    let sequence = number(unit, "sequence_number", at + 5, 6)?.0;
    let (length_field, length) = number(unit, "length", at + 11, 2)?;
    if !(20..=26).contains(&kind) || version >> 8 != 0xFE {
        return Err(NetError::Malformed(format!(
            "no DTLS record has content type {kind} and version 0x{version:04X}"
        )));
    }
    let start = at + 13;
    let end = start + length as usize;
    if end > unit.len() {
        return Err(NetError::Truncated {
            offset: start,
            needed: length as usize,
            available: unit.len() - start,
        });
    }
    let version_field = unit.make_field("version", at + 1..at + 3, version_text(version))?;
    let mut children = vec![
        kind_field,
        version_field,
        epoch_field,
        sequence,
        length_field,
    ];
    let body = start..end;
    if !body.is_empty() {
        match (kind, epoch) {
            (20, 0) if body.len() == 1 => {
                children.push(number(unit, "change_cipher_spec", start, 1)?.0);
            }
            (21, 0) if body.len() == 2 => {
                children.push(number(unit, "level", start, 1)?.0);
                children.push(number(unit, "description", start + 1, 1)?.0);
            }
            (22, 0) => children.extend(messages(unit, body, true)?),
            (24 | 26, 0) => children.push(bytes(unit, content_name(kind as u8), body)?),
            _ => children.push(unit.make_payload(body, PayloadReason::Encrypted, None)?),
        }
    }
    let mut facts = vec![("name", FieldValue::Text(content_name(kind as u8).into()))];
    if let Some(language) = language(version) {
        facts.push(("language", FieldValue::Text(language)));
    }
    Ok((
        unit.node(WireNode::Message, at..end, facts, &children)?,
        end,
    ))
}

/// A DTLS 1.3 record with the unified header (RFC 9147 §4): a byte of flags
/// and the epoch's low bits, then an optional connection id, an 8- or
/// 16-bit sequence number and an optional length.
fn unified(unit: &mut UnitWriter<'_>, at: usize, first: u8) -> Result<(NodeId, usize), NetError> {
    let connection = first & 0x10 != 0;
    let long = first & 0x08 != 0;
    let framed = first & 0x04 != 0;
    let range = at..at + 1;
    let subfields = [
        unit.make_bit_field("fixed", range.clone(), bits(0, 3), first >> 5)?,
        unit.make_bit_field(
            "connection_id_present",
            range.clone(),
            bits(3, 1),
            connection,
        )?,
        unit.make_bit_field("long_sequence_number", range.clone(), bits(4, 1), long)?,
        unit.make_bit_field("length_present", range.clone(), bits(5, 1), framed)?,
        unit.make_bit_field("epoch", range.clone(), bits(6, 2), first & 0x03)?,
    ];
    let header = packed(unit, "header", range, first.into(), &subfields)?;
    let mut children = vec![header];
    let end = if connection {
        if at + 1 < unit.len() {
            children.push(unit.make_payload(at + 1..unit.len(), PayloadReason::Encrypted, None)?);
        }
        unit.len()
    } else {
        let width = if long { 2 } else { 1 };
        children.push(number(unit, "sequence_number", at + 1, width)?.0);
        let mut start = at + 1 + width;
        let end = if framed {
            let (field, length) = number(unit, "length", start, 2)?;
            children.push(field);
            start += 2;
            let end = start + length as usize;
            if end > unit.len() {
                return Err(NetError::Truncated {
                    offset: start,
                    needed: length as usize,
                    available: unit.len() - start,
                });
            }
            end
        } else {
            unit.len()
        };
        if start < end {
            children.push(unit.make_payload(start..end, PayloadReason::Encrypted, None)?);
        }
        end
    };
    let facts = vec![
        ("name", FieldValue::Text("ciphertext".into())),
        ("language", FieldValue::Text("code:dtls@1.3".into())),
    ];
    Ok((
        unit.node(WireNode::Message, at..end, facts, &children)?,
        end,
    ))
}
