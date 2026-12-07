use crate::address::hex;
use crate::internet::bits;
use crate::tcp_field::TcpField;
use crate::{
    Demux, Dissector, Handoff, NetError, PortNumber, Transport, UnitWriter, internet_checksum,
};
use std::ops::Range;
use uast_core::{GrammarName, NodeId};

/// TCP (RFC 9293): ports, sequence and acknowledgment numbers, a data offset
/// and flags packed in one word, a window, a checksum and an urgent pointer,
/// then options up to the data offset and the segment's data, read as the
/// protocol its ports name.
///
/// Options are read by kind — maximum segment size, window scale, SACK,
/// timestamps, and the obsolete echo (RFC 1072) and connection count (T/TCP,
/// RFC 1644) options among the rest. The checksum covers a pseudo-header from
/// the IP packet; when that is there and the segment is whole, its verdict is
/// `checksum_valid`.
pub struct Tcp;

impl Dissector for Tcp {
    fn protocol(&self) -> GrammarName {
        "tcp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let source = PortNumber(unit.u16(0)?);
        let destination = PortNumber(unit.u16(2)?);
        unit.field(TcpField::SourcePort.name(), 0..2, source.0)?;
        unit.field(TcpField::DestinationPort.name(), 2..4, destination.0)?;
        unit.field(TcpField::Sequence.name(), 4..8, unit.u32(4)?)?;
        unit.field("acknowledgment", 8..12, unit.u32(8)?)?;
        let (_, word) = unit.packed(
            "offset_flags",
            12..14,
            &[
                (TcpField::DataOffset.name(), bits(0, 4)),
                ("reserved", bits(4, 3)),
                ("ae", bits(7, 1)),
                ("cwr", bits(8, 1)),
                ("ece", bits(9, 1)),
                ("urg", bits(10, 1)),
                ("ack", bits(11, 1)),
                ("psh", bits(12, 1)),
                (TcpField::Rst.name(), bits(13, 1)),
                (TcpField::Syn.name(), bits(14, 1)),
                (TcpField::Fin.name(), bits(15, 1)),
            ],
        )?;
        let offset = (word >> 12) as usize * 4;
        if offset < 20 {
            return Err(NetError::Malformed(format!(
                "TCP data offset {offset} is under 20"
            )));
        }
        unit.field("window", 14..16, unit.u16(14)?)?;
        unit.field("checksum", 16..18, unit.u16(16)?)?;
        unit.field("urgent_pointer", 18..20, unit.u16(18)?)?;
        unit.slice(0..offset)?;
        if let Some(endpoints) = unit.endpoints()
            && endpoints.length == unit.len()
        {
            let pseudo = endpoints.pseudo_header(6, unit.len());
            let valid = internet_checksum(&[&pseudo, unit.bytes()]) == 0;
            unit.attribute("checksum_valid", valid);
        }
        options(unit, 20..offset)?;
        Ok(Handoff::to(
            offset..unit.len(),
            Demux::Ports {
                transport: Transport::Tcp,
                source,
                destination,
            },
        ))
    }
}

/// TCP options: end of list (which holds the padding after it) and
/// no-operation are one byte; every other is a kind, a length counting both,
/// and data.
fn options(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<(), NetError> {
    let mut at = range.start;
    while at < range.end {
        let kind = unit.u8(at)?;
        let mut fields = vec![unit.make_field("kind", at..at + 1, kind)?];
        let end = match kind {
            0 => {
                if at + 1 < range.end {
                    fields.push(unit.make_field("padding", at + 1..range.end, 0u8)?);
                }
                range.end
            }
            1 => at + 1,
            _ => {
                let len = usize::from(unit.u8(at + 1)?);
                if len < 2 || at + len > range.end {
                    return Err(NetError::Malformed(format!(
                        "TCP option {kind} at {at} has length {len}"
                    )));
                }
                fields.push(unit.make_field("length", at + 1..at + 2, len as u64)?);
                fields.extend(option_data(unit, kind, at + 2..at + len)?);
                at + len
            }
        };
        unit.option(kind, at..end, &fields)?;
        at = end;
    }
    Ok(())
}

/// The fields of one option's data, by kind; data of a length the kind does
/// not have, or of a kind not read here, is hex.
fn option_data(
    unit: &mut UnitWriter<'_>,
    kind: u8,
    data: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let at = data.start;
    let mut fields = Vec::new();
    match (kind, data.len()) {
        (_, 0) => {}
        (2, 2) => fields.push(unit.make_field("mss", data, unit.u16(at)?)?),
        (3, 1) => fields.push(unit.make_field("shift", data, unit.u8(at)?)?),
        (5, len) if len % 8 == 0 => {
            for block in (at..data.end).step_by(8) {
                fields.push(unit.make_field("left_edge", block..block + 4, unit.u32(block)?)?);
                fields.push(unit.make_field(
                    "right_edge",
                    block + 4..block + 8,
                    unit.u32(block + 4)?,
                )?);
            }
        }
        // Echo and echo reply (RFC 1072), and T/TCP's CC, CC.NEW and CC.ECHO.
        (6 | 7 | 11 | 12 | 13, 4) => fields.push(unit.make_field("value", data, unit.u32(at)?)?),
        (8, 8) => {
            fields.push(unit.make_field("value", at..at + 4, unit.u32(at)?)?);
            fields.push(unit.make_field("echo_reply", at + 4..at + 8, unit.u32(at + 4)?)?);
        }
        (28, 2) => fields.push(unit.make_field("user_timeout", data, unit.u16(at)?)?),
        _ => fields.push(unit.make_field("data", data.clone(), hex(unit.slice(data)?))?),
    }
    Ok(fields)
}
