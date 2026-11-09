//! TLS and DTLS handshake messages (RFC 5246 §7.4, RFC 8446 §4, RFC 6347
//! §4.3.2): the hellos with their extensions, the certificate chain read as
//! X.509, and the others kept as bytes, since what they hold depends on the
//! cipher suite or is sealed.

use super::extensions::extensions;
use super::side::Side;
use super::versions::{handshake_name, version_text};
use super::wire::{bytes, fills, group, number, numbers, opaque, or_bytes, uint, vector};
use crate::asn1::ber_reader::BerReader;
use crate::asn1::x509::CERTIFICATE;
use crate::{NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::NodeId;

/// The random a ServerHello carries when it is a HelloRetryRequest
/// (RFC 8446 §4.1.3): SHA-256 of "HelloRetryRequest".
const RETRY: [u8; 32] = [
    0xCF, 0x21, 0xAD, 0x74, 0xE5, 0x9A, 0x61, 0x11, 0xBE, 0x1D, 0x8C, 0x02, 0x1E, 0x65, 0xB8, 0x91,
    0xC2, 0xA2, 0x11, 0x16, 0x7A, 0xBB, 0x8C, 0x5E, 0x07, 0x9E, 0x09, 0xE2, 0xC8, 0xA8, 0x33, 0x9C,
];

/// The handshake messages in `range`, the contents of one record. A message
/// the record ends before is kept as a fragment, whose rest is in the next
/// record. DTLS (`dtls`) adds a sequence number and a fragment's offset
/// and length to each message's header.
pub(super) fn messages(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
    dtls: bool,
) -> Result<Vec<NodeId>, NetError> {
    let header = if dtls { 12 } else { 4 };
    let mut nodes = Vec::new();
    let mut at = range.start;
    while at < range.end {
        if range.end - at < header {
            nodes.push(unit.make_payload(at..range.end, PayloadReason::Fragment, None)?);
            break;
        }
        let (kind_field, kind) = number(unit, "msg_type", at, 1)?;
        let (length_field, length) = number(unit, "length", at + 1, 3)?;
        let mut children = vec![kind_field, length_field];
        let mut carried = length;
        let mut whole = true;
        if dtls {
            children.push(number(unit, "message_seq", at + 4, 2)?.0);
            let (offset_field, offset) = number(unit, "fragment_offset", at + 6, 3)?;
            let (fragment_field, fragment) = number(unit, "fragment_length", at + 9, 3)?;
            children.extend([offset_field, fragment_field]);
            carried = fragment;
            whole = offset == 0 && fragment == length;
        }
        let start = at + header;
        let end = start.saturating_add(carried as usize);
        let kind = kind as u8;
        let mut name = handshake_name(kind);
        if end > range.end {
            // The message goes on in the next record.
            children.push(unit.make_payload(start..range.end, PayloadReason::Fragment, None)?);
            nodes.push(group(unit, name, at..range.end, &children)?);
            break;
        }
        let body = start..end;
        if !whole {
            if !body.is_empty() {
                children.push(unit.make_payload(body.clone(), PayloadReason::Fragment, None)?);
            }
        } else {
            if kind == 2 && unit.slice(body.clone())?.get(2..34) == Some(&RETRY[..]) {
                name = "hello_retry_request";
            }
            let read = body.clone();
            children.extend(or_bytes(unit, "body", body.clone(), |unit| {
                message(unit, kind, read, dtls)
            })?);
        }
        nodes.push(group(unit, name, at..end, &children)?);
        at = end;
    }
    Ok(nodes)
}

/// One whole message's body, which must fill `body`.
fn message(
    unit: &mut UnitWriter<'_>,
    kind: u8,
    body: Range<usize>,
    dtls: bool,
) -> Result<Vec<NodeId>, NetError> {
    match kind {
        // DTLS 1.0 and 1.2 hellos carry a cookie after the session; DTLS
        // 1.3's carry it in an extension, and say version 1.2 all the same,
        // so a hello that does not read with a cookie is read without one.
        1 if dtls => {
            let mark = unit.mark();
            match client_hello(unit, body.clone(), true) {
                Err(NetError::Tree(error)) => Err(NetError::Tree(error)),
                Err(_) => {
                    unit.rollback(mark);
                    client_hello(unit, body, false)
                }
                read => read,
            }
        }
        1 => client_hello(unit, body, false),
        2 => server_hello(unit, body),
        3 => {
            let mut nodes = vec![version(unit, body.start)?];
            let (cookie, end) = opaque(unit, "cookie", body.start + 2, 1, body.end)?;
            fills("a HelloVerifyRequest", end, body.end)?;
            nodes.push(cookie);
            Ok(nodes)
        }
        // A TLS 1.2 ticket (RFC 5077); TLS 1.3's is sealed.
        4 => {
            let lifetime = number(unit, "ticket_lifetime_hint", body.start, 4)?.0;
            let (ticket, end) = opaque(unit, "ticket", body.start + 4, 2, body.end)?;
            fills("a NewSessionTicket", end, body.end)?;
            Ok(vec![lifetime, ticket])
        }
        11 => certificates(unit, body),
        _ if body.is_empty() => Ok(Vec::new()),
        _ => Ok(vec![bytes(unit, "body", body)?]),
    }
}

fn version(unit: &mut UnitWriter<'_>, at: usize) -> Result<NodeId, NetError> {
    let value = uint(unit, at, 2)? as u16;
    unit.make_field("version", at..at + 2, version_text(value))
}

/// A ClientHello: the highest version offered, a random, the session to
/// resume, a DTLS 1.0 or 1.2 cookie (`cookie`), the cipher suites and compression methods offered,
/// and extensions.
fn client_hello(
    unit: &mut UnitWriter<'_>,
    body: Range<usize>,
    cookie: bool,
) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = vec![
        version(unit, body.start)?,
        bytes(unit, "random", body.start + 2..body.start + 34)?,
    ];
    let (session, mut at) = opaque(unit, "session_id", body.start + 34, 1, body.end)?;
    nodes.push(session);
    if cookie {
        let (field, end) = opaque(unit, "cookie", at, 1, body.end)?;
        nodes.push(field);
        at = end;
    }
    let (suites, end) = numbers(unit, "cipher_suites", "cipher_suite", at, 2, 2, body.end)?;
    nodes.push(suites);
    let (methods, end) = numbers(
        unit,
        "compression_methods",
        "compression_method",
        end,
        1,
        1,
        body.end,
    )?;
    nodes.push(methods);
    at = end;
    if at < body.end {
        let (block, end) = extensions(unit, at, body.end, Side::Client)?;
        nodes.push(block);
        at = end;
    }
    fills("a ClientHello", at, body.end)?;
    Ok(nodes)
}

/// A ServerHello or HelloRetryRequest: the version chosen, a random, the
/// session, the cipher suite and compression method chosen, and extensions.
fn server_hello(unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = vec![
        version(unit, body.start)?,
        bytes(unit, "random", body.start + 2..body.start + 34)?,
    ];
    let (session, at) = opaque(unit, "session_id", body.start + 34, 1, body.end)?;
    nodes.push(session);
    nodes.push(number(unit, "cipher_suite", at, 2)?.0);
    nodes.push(number(unit, "compression_method", at + 2, 1)?.0);
    let mut at = at + 3;
    if at < body.end {
        let (block, end) = extensions(unit, at, body.end, Side::Server)?;
        nodes.push(block);
        at = end;
    }
    fills("a ServerHello", at, body.end)?;
    Ok(nodes)
}

/// A TLS 1.2 Certificate message: a chain of DER certificates, each read as
/// X.509, or kept as bytes when it is not one.
fn certificates(unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let (length, chain) = vector(unit, body.start, 3, body.end)?;
    fills("a certificate chain", chain.end, body.end)?;
    let mut children = vec![length];
    let mut at = chain.start;
    while at < chain.end {
        let (entry_length, entry) = vector(unit, at, 3, chain.end)?;
        let mut entry_children = vec![entry_length];
        let range = entry.clone();
        entry_children.extend(or_bytes(unit, "certificate", entry.clone(), |unit| {
            if range.is_empty() {
                return Ok(Vec::new());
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
        children.push(group(
            unit,
            "certificate_entry",
            at..entry.end,
            &entry_children,
        )?);
        at = entry.end;
    }
    Ok(vec![group(unit, "certificate_list", body, &children)?])
}
