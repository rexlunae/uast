use crate::address::hex;
use crate::internet::bits;
use crate::{
    Demux, Dissector, Handoff, NetError, PayloadReason, PortNumber, Transport, UnitWriter,
    internet_checksum,
};
use std::ops::Range;
use uast_core::GrammarName;

/// DCCP (RFC 4340): ports, a data offset, a congestion-control value and
/// checksum coverage packed in a byte, a checksum, the packet type and
/// whether sequence numbers are 48 bits or 24, the sequence number, an
/// acknowledgment for every type but Request and Data, the type's own
/// fields, options to the data offset, and the data.
///
/// The checksum covers a pseudo-header from the IP packet, the header, and
/// as much of the data as the coverage says; its verdict is `checksum_valid`.
pub struct Dccp;

const REQUEST: u64 = 0;
const RESPONSE: u64 = 1;
const DATA: u64 = 2;
const RESET: u64 = 7;

impl Dissector for Dccp {
    fn protocol(&self) -> GrammarName {
        "dccp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let source = PortNumber(unit.u16(0)?);
        let destination = PortNumber(unit.u16(2)?);
        unit.field("source_port", 0..2, source.0)?;
        unit.field("destination_port", 2..4, destination.0)?;
        let offset = usize::from(unit.u8(4)?) * 4;
        unit.field("data_offset", 4..5, (offset / 4) as u64)?;
        let (_, cov) = unit.packed(
            "ccval_cscov",
            5..6,
            &[("ccval", bits(0, 4)), ("checksum_coverage", bits(4, 4))],
        )?;
        unit.field("checksum", 6..8, unit.u16(6)?)?;
        let (_, word) = unit.packed(
            "type_x",
            8..9,
            &[
                ("reserved", bits(0, 3)),
                ("type", bits(3, 4)),
                ("extended_sequence", bits(7, 1)),
            ],
        )?;
        let kind = (word >> 1) & 0x0F;
        let extended = word & 1 == 1;
        let mut at = if extended {
            unit.field("reserved2", 9..10, unit.u8(9)?)?;
            unit.field("sequence", 10..16, read48(unit, 10)?)?;
            16
        } else {
            unit.field("sequence", 9..12, read24(unit, 9)?)?;
            12
        };
        if kind != REQUEST && kind != DATA {
            if extended {
                unit.field("ack_reserved", at..at + 2, unit.u16(at)?)?;
                unit.field("acknowledgment", at + 2..at + 8, read48(unit, at + 2)?)?;
                at += 8;
            } else {
                unit.field("ack_reserved", at..at + 1, unit.u8(at)?)?;
                unit.field("acknowledgment", at + 1..at + 4, read24(unit, at + 1)?)?;
                at += 4;
            }
        }
        match kind {
            REQUEST | RESPONSE => {
                unit.field("service_code", at..at + 4, unit.u32(at)?)?;
                at += 4;
            }
            RESET => {
                unit.field("reset_code", at..at + 1, unit.u8(at)?)?;
                for (index, name) in ["data1", "data2", "data3"].into_iter().enumerate() {
                    let byte = at + 1 + index;
                    unit.field(name, byte..byte + 1, unit.u8(byte)?)?;
                }
                at += 4;
            }
            _ => {}
        }
        if offset < at {
            return Err(NetError::Malformed(format!(
                "DCCP data offset {offset} is inside its {at}-byte header"
            )));
        }
        unit.slice(0..offset)?;
        options(unit, at..offset)?;

        if let Some(endpoints) = unit.endpoints()
            && endpoints.length == unit.len()
        {
            let covered = match cov & 0x0F {
                0 => unit.len(),
                n => (offset + (n as usize - 1) * 4).min(unit.len()),
            };
            let pseudo = endpoints.pseudo_header(33, unit.len());
            let valid = internet_checksum(&[&pseudo, unit.slice(0..covered)?]) == 0;
            unit.attribute("checksum_valid", valid);
        }
        let data = offset..unit.len();
        Ok(if data.is_empty() {
            Handoff::opaque(data, PayloadReason::Data)
        } else {
            Handoff::to(
                data,
                Demux::Ports {
                    transport: Transport::Dccp,
                    source,
                    destination,
                },
            )
        })
    }
}

fn read24(unit: &UnitWriter<'_>, at: usize) -> Result<u64, NetError> {
    Ok(unit
        .slice(at..at + 3)?
        .iter()
        .fold(0, |word, &byte| (word << 8) | u64::from(byte)))
}

fn read48(unit: &UnitWriter<'_>, at: usize) -> Result<u64, NetError> {
    Ok(unit
        .slice(at..at + 6)?
        .iter()
        .fold(0, |word, &byte| (word << 8) | u64::from(byte)))
}

/// DCCP options: types 0 to 31 are one byte (padding, mandatory, the slow
/// receiver flag), and the rest a type, a length counting both, and data.
fn options(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<(), NetError> {
    let mut at = range.start;
    while at < range.end {
        let kind = unit.u8(at)?;
        let mut fields = vec![unit.make_field("type", at..at + 1, kind)?];
        let end = if kind < 32 {
            at + 1
        } else {
            let len = usize::from(unit.u8(at + 1)?);
            if len < 2 || at + len > range.end {
                return Err(NetError::Malformed(format!(
                    "DCCP option {kind} at {at} has length {len}"
                )));
            }
            fields.push(unit.make_field("length", at + 1..at + 2, len as u64)?);
            if len > 2 {
                let data = unit.slice(at + 2..at + len)?;
                fields.push(unit.make_field("data", at + 2..at + len, hex(data))?);
            }
            at + len
        };
        unit.option(kind, at..end, &fields)?;
        at = end;
    }
    Ok(())
}
