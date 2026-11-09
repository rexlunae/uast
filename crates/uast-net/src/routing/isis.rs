use super::v4;
use crate::address::{hex, ipv6, mac};
use crate::internet::bits;
use crate::wire::{bytes, group, number, text};
use crate::{Dissector, Handoff, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId};

/// IS-IS (ISO/IEC 10589, with RFC 1195's IP extensions), which LLC carries
/// as an OSI network-layer protocol.
///
/// The common header gives the protocol discriminator, header length,
/// versions, system-id length, PDU type and maximum area addresses. Then a
/// LAN or point-to-point Hello's circuit, source, holding time, length,
/// priority and LAN or circuit id; a link-state PDU's length, lifetime, id,
/// sequence number, checksum and flags; a complete or partial sequence
/// numbers PDU's length, source and range. The rest are TLVs, each an
/// option: area addresses, IS neighbors, LSP entries, protocols supported,
/// IP and IPv6 interface addresses and the hostname are read field by
/// field; others stay bytes. System ids are written as three dotted groups
/// of four hexadecimal digits.
pub struct Isis;

impl Dissector for Isis {
    fn protocol(&self) -> GrammarName {
        "isis".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        if unit.u8(0)? != 0x83 {
            return Err(NetError::Malformed(format!(
                "IS-IS discriminator {:#04x}",
                unit.u8(0)?
            )));
        }
        let header_length = usize::from(unit.u8(1)?);
        let id = match unit.u8(3)? {
            0 => 6,
            255 => 0,
            id => usize::from(id),
        };
        let kind = unit.u8(4)? & 0x1F;
        unit.field("irpd", 0..1, 0x83u8)?;
        unit.field("header_length", 1..2, header_length as u64)?;
        unit.field("version", 2..3, unit.u8(2)?)?;
        unit.field("id_length", 3..4, unit.u8(3)?)?;
        unit.packed(
            "pdu_type",
            4..5,
            &[("reserved", bits(0, 3)), ("type", bits(3, 5))],
        )?;
        unit.field("version2", 5..6, unit.u8(5)?)?;
        unit.field("reserved", 6..7, unit.u8(6)?)?;
        unit.field("max_area_addresses", 7..8, unit.u8(7)?)?;
        let at = 8;
        let (length_at, fixed) = match kind {
            15 | 16 => {
                circuit(unit, at)?;
                system(unit, "source_id", at + 1..at + 1 + id)?;
                let at = at + 1 + id;
                unit.field("holding_time", at..at + 2, unit.u16(at)?)?;
                unit.packed(
                    "priority",
                    at + 4..at + 5,
                    &[("reserved", bits(0, 1)), ("priority", bits(1, 7))],
                )?;
                system(unit, "lan_id", at + 5..at + 6 + id)?;
                (at + 2, at + 6 + id)
            }
            17 => {
                circuit(unit, at)?;
                system(unit, "source_id", at + 1..at + 1 + id)?;
                let at = at + 1 + id;
                unit.field("holding_time", at..at + 2, unit.u16(at)?)?;
                unit.field("local_circuit_id", at + 4..at + 5, unit.u8(at + 4)?)?;
                (at + 2, at + 5)
            }
            18 | 20 => {
                unit.field("remaining_lifetime", at + 2..at + 4, unit.u16(at + 2)?)?;
                system(unit, "lsp_id", at + 4..at + 6 + id)?;
                let next = at + 6 + id;
                unit.field("sequence_number", next..next + 4, unit.u32(next)?)?;
                unit.field("checksum", next + 4..next + 6, unit.u16(next + 4)?)?;
                unit.packed(
                    "flags",
                    next + 6..next + 7,
                    &[
                        ("partition_repair", bits(0, 1)),
                        ("attached", bits(1, 4)),
                        ("overload", bits(5, 1)),
                        ("is_type", bits(6, 2)),
                    ],
                )?;
                (at, next + 7)
            }
            24 | 25 => {
                system(unit, "source_id", at + 2..at + 3 + id)?;
                let next = at + 3 + id;
                system(unit, "start_lsp_id", next..next + id + 2)?;
                system(unit, "end_lsp_id", next + id + 2..next + 2 * id + 4)?;
                (at, next + 2 * id + 4)
            }
            26 | 27 => {
                system(unit, "source_id", at + 2..at + 3 + id)?;
                (at, at + 3 + id)
            }
            _ => return Err(NetError::Malformed(format!("IS-IS PDU type {kind}"))),
        };
        let pdu_length = usize::from(unit.u16(length_at)?);
        unit.field("pdu_length", length_at..length_at + 2, pdu_length as u64)?;
        if header_length != fixed {
            return Err(NetError::Malformed(format!(
                "an IS-IS header of {header_length} bytes where its fields take {fixed}"
            )));
        }
        if pdu_length < header_length || pdu_length > unit.len() {
            return Err(NetError::Malformed(format!(
                "an IS-IS PDU of {pdu_length} bytes"
            )));
        }
        let mut cursor = header_length;
        while cursor < pdu_length {
            let code = unit.u8(cursor)?;
            let size = usize::from(unit.u8(cursor + 1)?);
            let end = cursor + 2 + size;
            if end > pdu_length {
                return Err(NetError::Malformed(format!("IS-IS TLV {code} overruns")));
            }
            let mut fields = vec![
                number(unit, "tlv_type", cursor, 1)?.0,
                number(unit, "tlv_length", cursor + 1, 1)?.0,
            ];
            let value = cursor + 2..end;
            let mark = unit.mark();
            match tlv(unit, code, value.clone()) {
                Ok(nodes) => fields.extend(nodes),
                Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
                Err(_) => {
                    unit.rollback(mark);
                    fields.push(bytes(unit, "value", value)?);
                }
            }
            unit.option(code, cursor..end, &fields)?;
            cursor = end;
        }
        if pdu_length < unit.len() {
            let rest = pdu_length..unit.len();
            unit.trailer("padding", rest.clone(), hex(unit.slice(rest)?))?;
        }
        Ok(Handoff::none())
    }
}

/// A Hello's circuit type.
fn circuit(unit: &mut UnitWriter<'_>, at: usize) -> Result<(), NetError> {
    unit.packed(
        "circuit_type",
        at..at + 1,
        &[("reserved", bits(0, 6)), ("circuit_type", bits(6, 2))],
    )?;
    Ok(())
}

/// A system id, with any pseudonode and fragment bytes after it.
fn system_id(bytes: &[u8]) -> String {
    let (id, rest) = bytes.split_at(bytes.len().min(6));
    let mut text = id
        .chunks(2)
        .map(|pair| {
            pair.iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(".");
    for byte in rest {
        text.push_str(&format!(".{byte:02x}"));
    }
    text
}

fn system(unit: &mut UnitWriter<'_>, name: &str, range: Range<usize>) -> Result<(), NetError> {
    let text = system_id(unit.slice(range.clone())?);
    unit.field(name, range, text)?;
    Ok(())
}

/// A TLV's value read field by field, or a refusal that keeps it as bytes.
fn tlv(unit: &mut UnitWriter<'_>, code: u8, range: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = Vec::new();
    let each = |width: usize| -> Result<std::iter::StepBy<Range<usize>>, NetError> {
        if range.len().is_multiple_of(width) {
            Ok(range.clone().step_by(width))
        } else {
            Err(NetError::Malformed(format!("IS-IS TLV {code}'s length")))
        }
    };
    match code {
        1 => {
            let mut at = range.start;
            while at < range.end {
                let size = usize::from(unit.u8(at)?);
                let end = at + 1 + size;
                if end > range.end {
                    return Err(NetError::Malformed("an IS-IS area address".into()));
                }
                let children = [
                    number(unit, "address_length", at, 1)?.0,
                    bytes(unit, "address", at + 1..end)?,
                ];
                nodes.push(group(unit, "area_address", at..end, &children)?);
                at = end;
            }
        }
        6 => {
            for at in each(6)? {
                let text = mac(unit.slice(at..at + 6)?);
                nodes.push(unit.make_field("neighbor", at..at + 6, text)?);
            }
        }
        9 => {
            for at in each(16)? {
                let id = system_id(unit.slice(at + 2..at + 10)?);
                let children = [
                    number(unit, "remaining_lifetime", at, 2)?.0,
                    unit.make_field("lsp_id", at + 2..at + 10, id)?,
                    number(unit, "sequence_number", at + 10, 4)?.0,
                    number(unit, "checksum", at + 14, 2)?.0,
                ];
                nodes.push(group(unit, "lsp_entry", at..at + 16, &children)?);
            }
        }
        129 => {
            for at in range.clone() {
                nodes.push(number(unit, "nlpid", at, 1)?.0);
            }
        }
        132 => {
            for at in each(4)? {
                nodes.push(v4(unit, "ip_address", at)?);
            }
        }
        137 => nodes.push(text(unit, "hostname", range.clone())?),
        232 => {
            for at in each(16)? {
                let text = ipv6(unit.slice(at..at + 16)?).expect("16 bytes");
                nodes.push(unit.make_field("ipv6_address", at..at + 16, text)?);
            }
        }
        _ => return Err(NetError::Malformed("kept as bytes".into())),
    }
    Ok(nodes)
}
