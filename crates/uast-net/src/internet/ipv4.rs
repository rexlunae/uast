use super::bits;
use crate::address::{hex, ipv4};
use crate::ip_field::IpField;
use crate::{
    Demux, Dissector, Endpoints, Handoff, IpProtocolNumber, NetError, PayloadReason, UnitWriter,
    internet_checksum,
};
use std::net::{IpAddr, Ipv4Addr};
use uast_core::GrammarName;

/// IPv4 (RFC 791): a twenty-byte header, options up to the length its IHL
/// gives, and a payload up to its total length.
///
/// Bytes past the total length are the link's padding and stay in this unit
/// as a trailer, since the link (Ethernet II) cannot tell where its payload
/// ends. A packet the capture cut short hands on what it has. A fragment is
/// one piece of a datagram, so its payload is a `fragment` until the pieces
/// are put back together; the header checksum's verdict is `checksum_valid`.
pub struct Ipv4;

impl Dissector for Ipv4 {
    fn protocol(&self) -> GrammarName {
        "ipv4".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, first) = unit.packed(
            "version_ihl",
            0..1,
            &[("version", bits(0, 4)), ("ihl", bits(4, 4))],
        )?;
        if first >> 4 != 4 {
            return Err(NetError::Malformed(format!(
                "IPv4 version field is {}",
                first >> 4
            )));
        }
        let header_len = usize::from((first & 0x0F) as u8) * 4;
        if header_len < 20 {
            return Err(NetError::Malformed(format!(
                "IPv4 header length {header_len} is under 20"
            )));
        }
        let header = unit.slice(0..header_len)?;
        unit.packed("tos", 1..2, &[("dscp", bits(0, 6)), ("ecn", bits(6, 2))])?;
        let written = usize::from(unit.u16(2)?);
        unit.field("total_length", 2..4, written as u64)?;
        // A sender that offloads segmentation to its card writes zero, and a
        // capture taken on that host sees the packet before the card fills it in.
        let total = if written == 0 {
            unit.attribute("length_from_capture", true);
            unit.len()
        } else {
            written
        };
        if total < header_len {
            return Err(NetError::Malformed(format!(
                "IPv4 total length {total} is under its header's {header_len}"
            )));
        }
        unit.field("identification", 4..6, unit.u16(4)?)?;
        let (_, word) = unit.packed(
            "flags_fragment_offset",
            6..8,
            &[
                ("reserved", bits(0, 1)),
                ("dont_fragment", bits(1, 1)),
                ("more_fragments", bits(2, 1)),
                ("fragment_offset", bits(3, 13)),
            ],
        )?;
        unit.field("ttl", 8..9, unit.u8(8)?)?;
        let protocol = unit.u8(9)?;
        unit.field("protocol", 9..10, protocol)?;
        unit.field("checksum", 10..12, unit.u16(10)?)?;
        unit.field(
            IpField::Source.name(),
            12..16,
            ipv4(unit.slice(12..16)?).expect("4 bytes"),
        )?;
        unit.field(
            IpField::Destination.name(),
            16..20,
            ipv4(unit.slice(16..20)?).expect("4 bytes"),
        )?;
        unit.attribute("checksum_valid", internet_checksum(&[header]) == 0);
        options(unit, 20..header_len)?;

        let end = total.min(unit.len());
        if total < unit.len() {
            unit.trailer("padding", total..unit.len(), 0u8)?;
        }
        let payload = header_len..end;
        let fragment = word & 0x3FFF != 0;
        Ok(if fragment {
            Handoff::opaque(payload, PayloadReason::Fragment)
        } else {
            let address = |at: usize| -> Result<IpAddr, NetError> {
                let octets: [u8; 4] = unit.slice(at..at + 4)?.try_into().expect("4 bytes");
                Ok(IpAddr::V4(Ipv4Addr::from(octets)))
            };
            Handoff::to(payload, Demux::IpProtocol(IpProtocolNumber(protocol))).between(Endpoints {
                source: address(12)?,
                destination: address(16)?,
                length: total - header_len,
            })
        })
    }
}

/// IPv4 options: end of list and no-operation are one byte; every other
/// option is a type, a length counting both, and data. Bytes after an end of
/// list are padding, which that option holds.
fn options(unit: &mut UnitWriter<'_>, range: std::ops::Range<usize>) -> Result<(), NetError> {
    let mut at = range.start;
    while at < range.end {
        let kind = unit.u8(at)?;
        let mut fields = vec![unit.make_field("type", at..at + 1, kind)?];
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
                        "IPv4 option {kind} at {at} has length {len}"
                    )));
                }
                fields.push(unit.make_field("length", at + 1..at + 2, len as u64)?);
                if len > 2 {
                    let data = unit.slice(at + 2..at + len)?;
                    fields.push(unit.make_field("data", at + 2..at + len, hex(data))?);
                }
                at + len
            }
        };
        unit.option(kind, at..end, &fields)?;
        at = end;
    }
    Ok(())
}
