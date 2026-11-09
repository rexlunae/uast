//! SSL 2.0 records and the four messages it sends in the clear (the
//! Netscape SSL 2.0 specification, and RFC 6101 appendix E.1 for the
//! version 2 ClientHello that SSL 3.0 and TLS clients sent for
//! compatibility). Every other message is sealed with the session key.

use super::versions::version_text;
use super::wire::{bytes, fills, group, number, or_bytes, packed, uint};
use crate::asn1::ber_reader::BerReader;
use crate::asn1::x509::CERTIFICATE;
use crate::internet::bits;
use crate::{FieldValue, NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::{NodeId, WireNode};

/// Where an SSL 2.0 conversation stands, as one direction of it shows.
#[derive(Debug, Default)]
pub(super) struct Ssl2 {
    /// The records after this are SSL 2.0's, not SSL 3.0's or TLS's: the
    /// client offered only version 2, or a server answered in it.
    pub(super) records: bool,
    /// Keys are exchanged, so what follows is sealed.
    pub(super) sealed: bool,
}

impl Ssl2 {
    /// Whether a record at `at` whose first byte is `first` is an SSL 2.0
    /// record: a two-byte header always sets its top bit, which no SSL 3.0
    /// or TLS content type does.
    pub(super) fn opens(&self, first: u8) -> bool {
        first & 0x80 != 0 || self.records
    }

    /// The record at `at`, as a message, and where it ends. `first` says the
    /// record opens the bytes, so it must be a hello.
    pub(super) fn record(
        &mut self,
        unit: &mut UnitWriter<'_>,
        at: usize,
        first: bool,
    ) -> Result<(NodeId, usize), NetError> {
        let word = uint(unit, at, 2)?;
        let short = word & 0x8000 != 0;
        let (length, header) = if short {
            (word & 0x7FFF, 2)
        } else {
            (word & 0x3FFF, 3)
        };
        let mut children = Vec::new();
        let mut subfields =
            vec![unit.make_bit_field("two_byte_header", at..at + 2, bits(0, 1), short)?];
        if short {
            subfields.push(unit.make_bit_field("length", at..at + 2, bits(1, 15), length)?);
        } else {
            subfields.push(unit.make_bit_field(
                "is_escape",
                at..at + 2,
                bits(1, 1),
                word & 0x4000 != 0,
            )?);
            subfields.push(unit.make_bit_field("length", at..at + 2, bits(2, 14), length)?);
        }
        children.push(packed(unit, "header", at..at + 2, word, &subfields)?);
        if !short {
            children.push(number(unit, "padding", at + 2, 1)?.0);
        }
        let start = at + header;
        let end = start + length as usize;
        if end > unit.len() {
            if first {
                return Err(NetError::Truncated {
                    offset: start,
                    needed: length as usize,
                    available: unit.len().saturating_sub(start),
                });
            }
            children.push(unit.make_payload(start..unit.len(), PayloadReason::Fragment, None)?);
            return Ok((self.message(unit, at..unit.len(), &children)?, unit.len()));
        }
        let body = start..end;
        let kind = if self.sealed || body.is_empty() {
            None
        } else {
            Some(unit.u8(start)?).filter(|kind| matches!(kind, 0 | 1 | 2 | 4))
        };
        if first && !matches!(kind, Some(1 | 4)) {
            return Err(NetError::Malformed(
                "an SSL 2.0 conversation opens with a hello".into(),
            ));
        }
        match kind {
            Some(kind) => {
                let read = body.clone();
                let nodes = or_bytes(unit, "body", body.clone(), |unit| {
                    self.clear(unit, kind, read)
                })?;
                children.extend(nodes);
            }
            None if body.is_empty() => {}
            None => children.push(unit.make_payload(body, PayloadReason::Encrypted, None)?),
        }
        Ok((self.message(unit, at..end, &children)?, end))
    }

    fn message(
        &self,
        unit: &mut UnitWriter<'_>,
        range: Range<usize>,
        children: &[NodeId],
    ) -> Result<NodeId, NetError> {
        unit.node(
            WireNode::Message,
            range,
            vec![
                ("name", FieldValue::Text("record".into())),
                ("language", FieldValue::Text("code:ssl@2.0".into())),
            ],
            children,
        )
    }

    /// A message SSL 2.0 sends in the clear, which must fill `body`.
    fn clear(
        &mut self,
        unit: &mut UnitWriter<'_>,
        kind: u8,
        body: Range<usize>,
    ) -> Result<Vec<NodeId>, NetError> {
        let at = body.start;
        let msg_type = number(unit, "msg_type", at, 1)?.0;
        let node = match kind {
            0 => {
                let code = number(unit, "error_code", at + 1, 2)?.0;
                fills("an ERROR", at + 3, body.end)?;
                group(unit, "error", body, &[msg_type, code])?
            }
            1 => {
                let offered = uint(unit, at + 1, 2)? as u16;
                let version = unit.make_field("version", at + 1..at + 3, version_text(offered))?;
                let (specs_field, specs) = number(unit, "cipher_specs_length", at + 3, 2)?;
                let (session_field, session) = number(unit, "session_id_length", at + 5, 2)?;
                let (challenge_field, challenge) = number(unit, "challenge_length", at + 7, 2)?;
                let mut children = vec![
                    msg_type,
                    version,
                    specs_field,
                    session_field,
                    challenge_field,
                ];
                let end = self.lists(
                    unit,
                    at + 9,
                    &[
                        ("cipher_specs", specs),
                        ("session_id", session),
                        ("challenge", challenge),
                    ],
                    &mut children,
                )?;
                fills("a CLIENT-HELLO", end, body.end)?;
                // A client that offers SSL 3.0 or later goes on in its records.
                self.records = offered == 0x0002;
                group(unit, "client_hello", body, &children)?
            }
            2 => {
                let cipher = number(unit, "cipher_kind", at + 1, 3)?.0;
                let (clear_field, clear) = number(unit, "clear_key_length", at + 4, 2)?;
                let (sealed_field, sealed) = number(unit, "encrypted_key_length", at + 6, 2)?;
                let (arg_field, arg) = number(unit, "key_arg_length", at + 8, 2)?;
                let mut children = vec![msg_type, cipher, clear_field, sealed_field, arg_field];
                let end = self.lists(
                    unit,
                    at + 10,
                    &[
                        ("clear_key", clear),
                        ("encrypted_key", sealed),
                        ("key_arg", arg),
                    ],
                    &mut children,
                )?;
                fills("a CLIENT-MASTER-KEY", end, body.end)?;
                self.sealed = true;
                group(unit, "client_master_key", body, &children)?
            }
            _ => {
                let hit = number(unit, "session_id_hit", at + 1, 1)?.0;
                let (kind_field, certificate_type) = number(unit, "certificate_type", at + 2, 1)?;
                let chosen = uint(unit, at + 3, 2)? as u16;
                let version = unit.make_field("version", at + 3..at + 5, version_text(chosen))?;
                let (certificate_field, certificate) =
                    number(unit, "certificate_length", at + 5, 2)?;
                let (specs_field, specs) = number(unit, "cipher_specs_length", at + 7, 2)?;
                let (connection_field, connection) =
                    number(unit, "connection_id_length", at + 9, 2)?;
                let mut children = vec![
                    msg_type,
                    hit,
                    kind_field,
                    version,
                    certificate_field,
                    specs_field,
                    connection_field,
                ];
                let start = at + 11;
                let certificate_end = start + certificate as usize;
                if certificate_end > body.end {
                    return Err(NetError::Malformed(
                        "a certificate overruns its SERVER-HELLO".into(),
                    ));
                }
                if certificate > 0 {
                    let range = start..certificate_end;
                    children.extend(or_bytes(unit, "certificate", range.clone(), |unit| {
                        if certificate_type != 1 {
                            return Err(NetError::Malformed("not an X.509 certificate".into()));
                        }
                        let (node, end) = BerReader::new(unit, true).read(
                            range.start,
                            range.end,
                            &CERTIFICATE,
                            Some("certificate"),
                        )?;
                        fills("a certificate", end, range.end)?;
                        Ok(vec![node])
                    })?);
                }
                let end = self.lists(
                    unit,
                    certificate_end,
                    &[("cipher_specs", specs), ("connection_id", connection)],
                    &mut children,
                )?;
                fills("a SERVER-HELLO", end, body.end)?;
                self.records = true;
                self.sealed = true;
                group(unit, "server_hello", body, &children)?
            }
        };
        Ok(vec![node])
    }

    /// Byte strings one after another, whose lengths came first: cipher
    /// specs, three bytes each, as numbers, and the rest as bytes.
    fn lists(
        &self,
        unit: &mut UnitWriter<'_>,
        mut at: usize,
        lists: &[(&str, u64)],
        children: &mut Vec<NodeId>,
    ) -> Result<usize, NetError> {
        for &(name, length) in lists {
            let end = at + length as usize;
            if end > unit.len() {
                return Err(NetError::Truncated {
                    offset: at,
                    needed: length as usize,
                    available: unit.len() - at,
                });
            }
            if length == 0 {
                continue;
            }
            if name == "cipher_specs" {
                if !length.is_multiple_of(3) {
                    return Err(NetError::Malformed(format!(
                        "cipher specs of {length} bytes"
                    )));
                }
                let mut specs = Vec::new();
                for start in (at..end).step_by(3) {
                    specs.push(number(unit, "cipher_spec", start, 3)?.0);
                }
                children.push(group(unit, name, at..end, &specs)?);
            } else {
                children.push(bytes(unit, name, at..end)?);
            }
            at = end;
        }
        Ok(at)
    }
}
