use super::handshake::messages;
use super::ssl2::Ssl2;
use super::versions::{language, version_text};
use crate::wire::{bytes, number, uint};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::{GrammarName, NodeId, WireNode};

/// SSL 3.0 and TLS 1.0 to 1.3 (RFC 6101, 2246, 4346, 5246, 8446), and the
/// SSL 2.0 records that come before them on the same port.
///
/// Every record in the bytes is a message — its content type, version and
/// length, then what it holds — whose `language` is the version its record
/// layer names (TLS 1.3 records name 1.2, and its hellos' supported
/// versions extension says 1.3). Handshake messages are read up to the
/// point of encryption: the hellos and their extensions, the certificate
/// chain as X.509, and the others as bytes; once a side changes cipher
/// spec, its handshake and alerts are sealed, and application data always
/// is — except a second ClientHello a TLS 1.3 client sends after its
/// compatibility ChangeCipherSpec. A record the bytes end inside keeps its rest as a fragment.
pub struct Tls {
    protocol: GrammarName,
}

impl Tls {
    /// The readers for TLS and for SSL, which share their record layer.
    pub fn all() -> [Self; 2] {
        ["tls", "ssl"].map(|name| Self {
            protocol: name.parse().expect("listed"),
        })
    }
}

/// The longest record body TLS allows: 2^14 bytes, and 2048 more for the
/// expansion a cipher adds.
const LONGEST: u64 = (1 << 14) + 2048;

impl Dissector for Tls {
    fn protocol(&self) -> GrammarName {
        self.protocol
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut ssl2 = Ssl2::default();
        let mut sealed = false;
        let mut at = 0;
        while at < unit.len() {
            let mark = unit.mark();
            let first = unit.u8(at)?;
            let read = if ssl2.opens(first) {
                ssl2.record(unit, at, at == 0)
            } else {
                record(unit, at, &mut sealed)
            };
            match read {
                Ok((message, end)) => {
                    unit.message(message);
                    at = end;
                }
                Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
                Err(refusal) if at == 0 => return Err(refusal),
                // Bytes after a record that are no record.
                Err(_) => {
                    unit.rollback(mark);
                    return Ok(Handoff::opaque(at..unit.len(), PayloadReason::Malformed));
                }
            }
        }
        Ok(Handoff::none())
    }
}

/// The SSL 3.0 or TLS record at `at`, as a message, and where it ends.
fn record(
    unit: &mut UnitWriter<'_>,
    at: usize,
    sealed: &mut bool,
) -> Result<(NodeId, usize), NetError> {
    if unit.len() - at < 5 && at > 0 {
        // A record header the bytes end inside.
        let rest = unit.make_payload(at..unit.len(), PayloadReason::Fragment, None)?;
        let message = unit.node(
            WireNode::Message,
            at..unit.len(),
            vec![("name", FieldValue::Text("record".into()))],
            &[rest],
        )?;
        return Ok((message, unit.len()));
    }
    let (kind_field, kind) = number(unit, "content_type", at, 1)?;
    let version = uint(unit, at + 1, 2)? as u16;
    let (length_field, length) = number(unit, "length", at + 3, 2)?;
    if !(20..=25).contains(&kind) || version >> 8 != 3 || version & 0xFF > 4 || length > LONGEST {
        return Err(NetError::Malformed(format!(
            "no SSL or TLS record has content type {kind}, version 0x{version:04X} and length {length}"
        )));
    }
    let version_field = unit.make_field("version", at + 1..at + 3, version_text(version))?;
    let mut children = vec![kind_field, version_field, length_field];
    let start = at + 5;
    let end = (start + length as usize).min(unit.len());
    let body = start..end;
    if end < start + length as usize {
        children.push(unit.make_payload(body, PayloadReason::Fragment, None)?);
    } else if !body.is_empty() {
        match kind {
            20 if body.len() == 1 => {
                children.push(number(unit, "change_cipher_spec", start, 1)?.0);
                *sealed = true;
            }
            21 if !*sealed && body.len() == 2 => {
                children.push(number(unit, "level", start, 1)?.0);
                children.push(number(unit, "description", start + 1, 1)?.0);
            }
            22 if !*sealed || retry_hello(unit, &body)? => {
                children.extend(messages(unit, body, false)?)
            }
            24 if !*sealed => children.push(bytes(unit, "heartbeat", body)?),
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

/// Whether a handshake record after a change of cipher spec is a second
/// ClientHello in the clear, which a TLS 1.3 client sends after its
/// compatibility ChangeCipherSpec (RFC 8446 §D.4) when the server asks it
/// to retry: one whole ClientHello filling the record. A sealed Finished
/// matching that by chance would need its first four bytes to say so.
fn retry_hello(unit: &UnitWriter<'_>, body: &std::ops::Range<usize>) -> Result<bool, NetError> {
    Ok(body.len() > 4
        && unit.u8(body.start)? == 1
        && uint(unit, body.start + 1, 3)? as usize == body.len() - 4)
}

/// A record's content type's name (the IANA TLS ContentType registry).
pub(super) fn content_name(kind: u8) -> &'static str {
    match kind {
        20 => "change_cipher_spec",
        21 => "alert",
        22 => "handshake",
        23 => "application_data",
        24 => "heartbeat",
        25 => "tls12_cid",
        26 => "ack",
        _ => "record",
    }
}
