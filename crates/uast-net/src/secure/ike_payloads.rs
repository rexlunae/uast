//! IKE payloads (RFC 2408 §3, RFC 2407 §4.6, RFC 7296 §3): what each holds
//! after its generic header, for IKEv1 and IKEv2, whose numbers differ.

use crate::address::{ipv4, ipv6};
use crate::asn1::ber_reader::BerReader;
use crate::asn1::x509::CERTIFICATE;
use crate::internet::bits;
use crate::wire::{bytes, fills, group, number, or_bytes, packed, uint};
use crate::{NetError, UnitWriter};
use std::ops::Range;
use uast_core::NodeId;

/// A payload's name, by the version of IKE it is in and its type.
pub(super) fn name(major: u8, kind: u8) -> &'static str {
    match (major, kind) {
        (1, 1) | (2, 33) => "security_association",
        (1, 2) => "proposal",
        (1, 3) => "transform",
        (1, 4) | (2, 34) => "key_exchange",
        (1, 5) => "identification",
        (2, 35) => "identification_initiator",
        (2, 36) => "identification_responder",
        (1, 6) | (2, 37) => "certificate",
        (1, 7) | (2, 38) => "certificate_request",
        (1, 8) => "hash",
        (1, 9) => "signature",
        (2, 39) => "authentication",
        (1, 10) | (2, 40) => "nonce",
        (1, 11) | (2, 41) => "notify",
        (1, 12) | (2, 42) => "delete",
        (1, 13) | (2, 43) => "vendor_id",
        (1, 20 | 130) => "nat_discovery",
        (1, 21 | 131) => "nat_original_address",
        (2, 44) => "traffic_selector_initiator",
        (2, 45) => "traffic_selector_responder",
        (2, 46) => "encrypted",
        (2, 47) => "configuration",
        (2, 48) => "extensible_authentication",
        (2, 53) => "encrypted_fragment",
        _ => "payload",
    }
}

/// A payload's body, which must fill `body`; bytes when it is not what its
/// type says.
pub(super) fn body(
    unit: &mut UnitWriter<'_>,
    major: u8,
    kind: u8,
    body: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let read = body.clone();
    or_bytes(unit, "data", body, |unit| contents(unit, major, kind, read))
}

fn contents(
    unit: &mut UnitWriter<'_>,
    major: u8,
    kind: u8,
    body: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let at = body.start;
    let mut nodes = Vec::new();
    let end = match (major, kind) {
        (1, 1) => {
            nodes.push(number(unit, "doi", at, 4)?.0);
            nodes.push(number(unit, "situation", at + 4, 4)?.0);
            proposals(unit, major, at + 8, body.end, &mut nodes)?
        }
        (2, 33) => proposals(unit, major, at, body.end, &mut nodes)?,
        (2, 34) => {
            nodes.push(number(unit, "dh_group", at, 2)?.0);
            nodes.push(number(unit, "reserved", at + 2, 2)?.0);
            rest(unit, "key_exchange_data", at + 4, body.end, &mut nodes)?
        }
        (1, 5) => {
            let (kind_field, id_type) = number(unit, "id_type", at, 1)?;
            nodes.push(kind_field);
            nodes.push(number(unit, "protocol_id", at + 1, 1)?.0);
            nodes.push(number(unit, "port", at + 2, 2)?.0);
            identification(unit, id_type, at + 4..body.end, &mut nodes)?
        }
        (2, 35 | 36) => {
            let (kind_field, id_type) = number(unit, "id_type", at, 1)?;
            nodes.push(kind_field);
            nodes.push(number(unit, "reserved", at + 1, 3)?.0);
            identification(unit, id_type, at + 4..body.end, &mut nodes)?
        }
        (1, 6) | (2, 37) => {
            let (encoding_field, encoding) = number(unit, "encoding", at, 1)?;
            nodes.push(encoding_field);
            let data = at + 1..body.end;
            // X.509 Certificate - Signature.
            if encoding == 4 && !data.is_empty() {
                let range = data.clone();
                nodes.extend(or_bytes(unit, "certificate_data", data, |unit| {
                    let (node, end) = BerReader::new(unit, true).read(
                        range.start,
                        range.end,
                        &CERTIFICATE,
                        Some("certificate"),
                    )?;
                    fills("a certificate", end, range.end)?;
                    Ok(vec![node])
                })?);
                body.end
            } else {
                rest(unit, "certificate_data", at + 1, body.end, &mut nodes)?
            }
        }
        (1, 7) | (2, 38) => {
            nodes.push(number(unit, "encoding", at, 1)?.0);
            rest(
                unit,
                "certification_authority",
                at + 1,
                body.end,
                &mut nodes,
            )?
        }
        (2, 39) => {
            nodes.push(number(unit, "auth_method", at, 1)?.0);
            nodes.push(number(unit, "reserved", at + 1, 3)?.0);
            rest(unit, "authentication_data", at + 4, body.end, &mut nodes)?
        }
        (1, 11) => {
            nodes.push(number(unit, "doi", at, 4)?.0);
            notify(unit, at + 4, body.end, &mut nodes)?
        }
        (2, 41) => notify(unit, at, body.end, &mut nodes)?,
        (1, 12) => {
            nodes.push(number(unit, "doi", at, 4)?.0);
            delete(unit, at + 4, body.end, &mut nodes)?
        }
        (2, 42) => delete(unit, at, body.end, &mut nodes)?,
        (2, 44 | 45) => selectors(unit, at, body.end, &mut nodes)?,
        (2, 47) => {
            nodes.push(number(unit, "cfg_type", at, 1)?.0);
            nodes.push(number(unit, "reserved", at + 1, 3)?.0);
            let mut cursor = at + 4;
            while cursor < body.end {
                let (kind_field, word) = number(unit, "attribute_type", cursor, 2)?;
                let (length_field, length) = number(unit, "length", cursor + 2, 2)?;
                let end = cursor + 4 + length as usize;
                if end > body.end || word & 0x8000 != 0 {
                    return Err(NetError::Malformed(format!(
                        "a configuration attribute at {cursor}"
                    )));
                }
                let mut children = vec![kind_field, length_field];
                if length > 0 {
                    children.push(bytes(unit, "value", cursor + 4..end)?);
                }
                nodes.push(group(unit, "attribute", cursor..end, &children)?);
                cursor = end;
            }
            cursor
        }
        (1, 8) => rest(unit, "hash_data", at, body.end, &mut nodes)?,
        (1, 9) => rest(unit, "signature_data", at, body.end, &mut nodes)?,
        (1, 4) => rest(unit, "key_exchange_data", at, body.end, &mut nodes)?,
        (1, 10) | (2, 40) => rest(unit, "nonce_data", at, body.end, &mut nodes)?,
        (1, 13) | (2, 43) => rest(unit, "vendor_id", at, body.end, &mut nodes)?,
        (1, 20 | 130) => rest(unit, "hash_data", at, body.end, &mut nodes)?,
        _ => rest(unit, "data", at, body.end, &mut nodes)?,
    };
    fills("an IKE payload", end, body.end)?;
    Ok(nodes)
}

/// The bytes from `at` to `end`, when there are any, as one field.
fn rest(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    end: usize,
    nodes: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    if at > end {
        return Err(NetError::Malformed(format!(
            "{name} starts past its payload"
        )));
    }
    if at < end {
        nodes.push(bytes(unit, name, at..end)?);
    }
    Ok(end)
}

/// Identification data, read by its type: an address, a name, or bytes.
fn identification(
    unit: &mut UnitWriter<'_>,
    id_type: u64,
    data: Range<usize>,
    nodes: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    let raw = unit.slice(data.clone())?;
    let value = match id_type {
        1 => ipv4(raw),
        5 => ipv6(raw),
        // FQDN, RFC 822 address.
        2 | 3 => Some(String::from_utf8_lossy(raw).into_owned()),
        _ => None,
    };
    match value {
        Some(value) => nodes.push(unit.make_field("identification_data", data.clone(), value)?),
        None => {
            rest(unit, "identification_data", data.start, data.end, nodes)?;
        }
    }
    Ok(data.end)
}

/// A notification: the protocol and SPI it concerns, its type, and data.
fn notify(
    unit: &mut UnitWriter<'_>,
    at: usize,
    end: usize,
    nodes: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    nodes.push(number(unit, "protocol_id", at, 1)?.0);
    let (size_field, size) = number(unit, "spi_size", at + 1, 1)?;
    nodes.push(size_field);
    nodes.push(number(unit, "notify_message_type", at + 2, 2)?.0);
    let data = at + 4 + size as usize;
    rest(unit, "spi", at + 4, data.min(end), nodes)?;
    rest(unit, "notification_data", data, end, nodes)
}

/// A deletion: the protocol, the SPIs' size and count, and the SPIs.
fn delete(
    unit: &mut UnitWriter<'_>,
    at: usize,
    end: usize,
    nodes: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    nodes.push(number(unit, "protocol_id", at, 1)?.0);
    let (size_field, size) = number(unit, "spi_size", at + 1, 1)?;
    let (count_field, count) = number(unit, "num_spis", at + 2, 2)?;
    nodes.extend([size_field, count_field]);
    let mut cursor = at + 4;
    for _ in 0..count {
        let next = cursor + size as usize;
        if next > end {
            return Err(NetError::Malformed(
                "a Delete payload's SPIs overrun it".into(),
            ));
        }
        if size > 0 {
            nodes.push(bytes(unit, "spi", cursor..next)?);
        }
        cursor = next;
    }
    Ok(cursor)
}

/// IKEv2 traffic selectors (RFC 7296 §3.13.1): address and port ranges.
fn selectors(
    unit: &mut UnitWriter<'_>,
    at: usize,
    end: usize,
    nodes: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    let (count_field, count) = number(unit, "number_of_tss", at, 1)?;
    nodes.push(count_field);
    nodes.push(number(unit, "reserved", at + 1, 3)?.0);
    let mut cursor = at + 4;
    for _ in 0..count {
        let (kind_field, kind) = number(unit, "ts_type", cursor, 1)?;
        let (length_field, length) = number(unit, "selector_length", cursor + 2, 2)?;
        let next = cursor + length as usize;
        let width = match kind {
            7 => 4,
            8 => 16,
            _ => return Err(NetError::Malformed(format!("traffic selector type {kind}"))),
        };
        if length as usize != 8 + 2 * width || next > end {
            return Err(NetError::Malformed(format!(
                "a traffic selector of {length} bytes"
            )));
        }
        let address = |unit: &UnitWriter<'_>, start: usize| -> Result<String, NetError> {
            let raw = unit.slice(start..start + width)?;
            Ok(if width == 4 { ipv4(raw) } else { ipv6(raw) }.expect("the width read"))
        };
        let start = address(unit, cursor + 8)?;
        let finish = address(unit, cursor + 8 + width)?;
        let children = [
            kind_field,
            number(unit, "ip_protocol_id", cursor + 1, 1)?.0,
            length_field,
            number(unit, "start_port", cursor + 4, 2)?.0,
            number(unit, "end_port", cursor + 6, 2)?.0,
            unit.make_field("starting_address", cursor + 8..cursor + 8 + width, start)?,
            unit.make_field("ending_address", cursor + 8 + width..next, finish)?,
        ];
        nodes.push(group(unit, "traffic_selector", cursor..next, &children)?);
        cursor = next;
    }
    Ok(cursor)
}

/// Proposals, each with the transforms it offers (RFC 2408 §3.5–3.6,
/// RFC 7296 §3.3). IKEv1 numbers each transform and gives it a one-byte id;
/// IKEv2 gives it a type and a two-byte id.
fn proposals(
    unit: &mut UnitWriter<'_>,
    major: u8,
    mut at: usize,
    end: usize,
    nodes: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    while at < end {
        let (last, _) = number(
            unit,
            if major == 1 {
                "next_payload"
            } else {
                "last_substruc"
            },
            at,
            1,
        )?;
        let reserved = number(unit, "reserved", at + 1, 1)?.0;
        let (length_field, length) = number(unit, "proposal_length", at + 2, 2)?;
        let next = at + length as usize;
        if length < 8 || next > end {
            return Err(NetError::Malformed(format!("a proposal of {length} bytes")));
        }
        let (size_field, size) = number(unit, "spi_size", at + 6, 1)?;
        let (count_field, count) = number(unit, "num_transforms", at + 7, 1)?;
        let mut children = vec![
            last,
            reserved,
            length_field,
            number(unit, "proposal_num", at + 4, 1)?.0,
            number(unit, "protocol_id", at + 5, 1)?.0,
            size_field,
            count_field,
        ];
        let mut cursor = at + 8;
        if size > 0 {
            if cursor + size as usize > next {
                return Err(NetError::Malformed("a proposal's SPI overruns it".into()));
            }
            children.push(bytes(unit, "spi", cursor..cursor + size as usize)?);
            cursor += size as usize;
        }
        for _ in 0..count {
            cursor = transform(unit, major, cursor, next, &mut children)?;
        }
        fills("a proposal", cursor, next)?;
        nodes.push(group(unit, "proposal", at..next, &children)?);
        at = next;
    }
    Ok(at)
}

fn transform(
    unit: &mut UnitWriter<'_>,
    major: u8,
    at: usize,
    end: usize,
    nodes: &mut Vec<NodeId>,
) -> Result<usize, NetError> {
    let length = uint(unit, at + 2, 2)?;
    let next = at + length as usize;
    if length < 8 || next > end {
        return Err(NetError::Malformed(format!(
            "a transform of {length} bytes"
        )));
    }
    let mut children = vec![
        number(
            unit,
            if major == 1 {
                "next_payload"
            } else {
                "last_substruc"
            },
            at,
            1,
        )?
        .0,
        number(unit, "reserved", at + 1, 1)?.0,
        number(unit, "transform_length", at + 2, 2)?.0,
    ];
    if major == 1 {
        children.push(number(unit, "transform_num", at + 4, 1)?.0);
        children.push(number(unit, "transform_id", at + 5, 1)?.0);
        children.push(number(unit, "reserved", at + 6, 2)?.0);
    } else {
        children.push(number(unit, "transform_type", at + 4, 1)?.0);
        children.push(number(unit, "reserved", at + 5, 1)?.0);
        children.push(number(unit, "transform_id", at + 6, 2)?.0);
    }
    let mut cursor = at + 8;
    while cursor < next {
        let word = uint(unit, cursor, 2)?;
        let short = word & 0x8000 != 0;
        let range = cursor..cursor + 2;
        let subfields = [
            unit.make_bit_field("format", range.clone(), bits(0, 1), short)?,
            unit.make_bit_field("type", range.clone(), bits(1, 15), word & 0x7FFF)?,
        ];
        let mut attribute = vec![packed(unit, "attribute_type", range, word, &subfields)?];
        let finish = if short {
            attribute.push(number(unit, "attribute_value", cursor + 2, 2)?.0);
            cursor + 4
        } else {
            let (length_field, length) = number(unit, "attribute_length", cursor + 2, 2)?;
            attribute.push(length_field);
            let finish = cursor + 4 + length as usize;
            if finish > next {
                return Err(NetError::Malformed(
                    "a transform attribute overruns it".into(),
                ));
            }
            if length > 0 {
                attribute.push(bytes(unit, "attribute_value", cursor + 4..finish)?);
            }
            finish
        };
        if finish > next {
            return Err(NetError::Malformed(
                "a transform attribute overruns it".into(),
            ));
        }
        children.push(group(unit, "attribute", cursor..finish, &attribute)?);
        cursor = finish;
    }
    nodes.push(group(unit, "transform", at..next, &children)?);
    Ok(next)
}
