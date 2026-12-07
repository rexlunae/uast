use super::bits;
use crate::address::{hex, ipv6};
use crate::ip_field::IpField;
use crate::{
    Demux, Dissector, Endpoints, Handoff, IpProtocolNumber, NetError, PayloadReason, UnitWriter,
};
use std::net::{IpAddr, Ipv6Addr};
use std::ops::Range;
use uast_core::{GrammarName, NodeId};

/// IPv6 (RFC 8200): a forty-byte header, then a chain of extension headers,
/// each naming the next, ending at the protocol of the payload.
///
/// The hop-by-hop, routing, fragment and destination options headers belong
/// to IPv6 and are its options, one per header, with the TLVs of the two
/// option headers inside. The authentication and ESP headers are protocols
/// of their own and end the chain as units. Bytes past the payload length are
/// the link's padding; a fragment's payload is a `fragment`.
pub struct Ipv6;

const HOP_BY_HOP: u8 = 0;
const ROUTING: u8 = 43;
const FRAGMENT: u8 = 44;
const NO_NEXT_HEADER: u8 = 59;
const DESTINATION_OPTIONS: u8 = 60;

impl Dissector for Ipv6 {
    fn protocol(&self) -> GrammarName {
        "ipv6".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, word) = unit.packed(
            "version_class_label",
            0..4,
            &[
                ("version", bits(0, 4)),
                ("traffic_class", bits(4, 8)),
                ("flow_label", bits(12, 20)),
            ],
        )?;
        if word >> 28 != 6 {
            return Err(NetError::Malformed(format!(
                "IPv6 version field is {}",
                word >> 28
            )));
        }
        let length = usize::from(unit.u16(4)?);
        unit.field("payload_length", 4..6, length as u64)?;
        let mut next = unit.u8(6)?;
        unit.field("next_header", 6..7, next)?;
        unit.field("hop_limit", 7..8, unit.u8(7)?)?;
        unit.field(
            IpField::Source.name(),
            8..24,
            ipv6(unit.slice(8..24)?).expect("16 bytes"),
        )?;
        unit.field(
            IpField::Destination.name(),
            24..40,
            ipv6(unit.slice(24..40)?).expect("16 bytes"),
        )?;

        // A jumbogram (RFC 2675) writes zero here and its length in a
        // hop-by-hop option; any other zero means no payload at all.
        let length = match length {
            0 if next == HOP_BY_HOP => jumbo_length(unit)?.unwrap_or(0),
            _ => length,
        };
        let end = (40 + length).min(unit.len());
        if 40 + length < unit.len() {
            unit.trailer("padding", 40 + length..unit.len(), 0u8)?;
        }

        let mut at = 40;
        let mut fragment = false;
        let mut later = false;
        // Where a routing header sends the packet last, which the transport's
        // pseudo-header names; `None` when its type does not say.
        let mut routed: Option<Option<IpAddr>> = None;
        while !later && matches!(next, HOP_BY_HOP | ROUTING | FRAGMENT | DESTINATION_OPTIONS) {
            let header_len = if next == FRAGMENT {
                8
            } else {
                (usize::from(unit.u8(at + 1)?) + 1) * 8
            };
            let range = at..at + header_len;
            if range.end > end {
                return Err(NetError::Truncated {
                    offset: at,
                    needed: header_len,
                    available: end - at,
                });
            }
            let mut fields = vec![unit.make_field("next_header", at..at + 1, unit.u8(at)?)?];
            match next {
                FRAGMENT => {
                    fields.push(unit.make_field("reserved", at + 1..at + 2, unit.u8(at + 1)?)?);
                    let word = unit.u16(at + 2)?;
                    fields.push(unit.make_bit_field(
                        "fragment_offset",
                        at + 2..at + 4,
                        bits(0, 13),
                        word >> 3,
                    )?);
                    fields.push(unit.make_bit_field(
                        "reserved_bits",
                        at + 2..at + 4,
                        bits(13, 2),
                        (word >> 1) & 3,
                    )?);
                    fields.push(unit.make_bit_field(
                        "more_fragments",
                        at + 2..at + 4,
                        bits(15, 1),
                        word & 1,
                    )?);
                    fields.push(unit.make_field(
                        "identification",
                        at + 4..at + 8,
                        unit.u32(at + 4)?,
                    )?);
                    fragment = word & 0xFFF9 != 0;
                    // Past the first fragment, the bytes are the middle of the
                    // fragmentable part, not the header this one names.
                    later = word >> 3 != 0;
                }
                ROUTING => {
                    fields.push(unit.make_field(
                        "header_length",
                        at + 1..at + 2,
                        unit.u8(at + 1)?,
                    )?);
                    fields.push(unit.make_field(
                        "routing_type",
                        at + 2..at + 3,
                        unit.u8(at + 2)?,
                    )?);
                    fields.push(unit.make_field(
                        "segments_left",
                        at + 3..at + 4,
                        unit.u8(at + 3)?,
                    )?);
                    let data = at + 4..range.end;
                    fields.push(unit.make_field("data", data.clone(), hex(unit.slice(data)?))?);
                    if unit.u8(at + 3)? > 0 {
                        routed = Some(final_destination(unit, unit.u8(at + 2)?, range.clone())?);
                    }
                }
                _ => {
                    fields.push(unit.make_field(
                        "header_length",
                        at + 1..at + 2,
                        unit.u8(at + 1)?,
                    )?);
                    fields.extend(tlvs(unit, at + 2..range.end)?);
                }
            }
            let kind = next;
            next = unit.u8(at)?;
            unit.option(kind, range, &fields)?;
            at += header_len;
        }

        let payload = at..end;
        Ok(if fragment {
            Handoff::opaque(payload, PayloadReason::Fragment)
        } else if next == NO_NEXT_HEADER {
            Handoff::opaque(payload, PayloadReason::Data)
        } else {
            let address = |at: usize| -> Result<IpAddr, NetError> {
                let octets: [u8; 16] = unit.slice(at..at + 16)?.try_into().expect("16 bytes");
                Ok(IpAddr::V6(Ipv6Addr::from(octets)))
            };
            let handoff = Handoff::to(payload, Demux::IpProtocol(IpProtocolNumber(next)));
            let destination = match routed {
                None => Some(address(24)?),
                Some(last) => last,
            };
            match destination {
                Some(destination) => handoff.between(Endpoints {
                    source: address(8)?,
                    destination,
                    length: (40 + length).saturating_sub(at),
                }),
                // Without the last destination, no pseudo-header can be built.
                None => handoff.unaddressed(),
            }
        })
    }
}

/// The address a routing header with segments left delivers to last: the
/// last address of a type 0 header (RFC 2460), the home address of a type 2
/// (RFC 6275), or segment 0 of a segment routing header (RFC 8754). Other
/// types do not say plainly, so they give `None`.
fn final_destination(
    unit: &UnitWriter<'_>,
    kind: u8,
    range: std::ops::Range<usize>,
) -> Result<Option<IpAddr>, NetError> {
    let at = match kind {
        0 if range.len() >= 24 => range.end - 16,
        2 | 4 if range.len() >= 24 => range.start + 8,
        _ => return Ok(None),
    };
    let octets: [u8; 16] = unit.slice(at..at + 16)?.try_into().expect("16 bytes");
    Ok(Some(IpAddr::V6(Ipv6Addr::from(octets))))
}

/// The payload length a Jumbo Payload option (type 0xC2) in the hop-by-hop
/// header right after the fixed header gives, if it has one.
fn jumbo_length(unit: &UnitWriter<'_>) -> Result<Option<usize>, NetError> {
    let header_end = 40 + (usize::from(unit.u8(41)?) + 1) * 8;
    let mut at = 42;
    while at < header_end.min(unit.len()) {
        let kind = unit.u8(at)?;
        if kind == 0 {
            at += 1;
            continue;
        }
        let len = usize::from(unit.u8(at + 1)?);
        if kind == 0xC2 && len == 4 {
            return Ok(Some(unit.u32(at + 2)? as usize));
        }
        at += 2 + len;
    }
    Ok(None)
}

/// The options inside a hop-by-hop or destination options header: Pad1 is
/// one zero byte, and every other option is a type, a length of its data,
/// and the data.
fn tlvs(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let mut options = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let kind = unit.u8(at)?;
        let mut fields = vec![unit.make_field("type", at..at + 1, kind)?];
        let end = if kind == 0 {
            at + 1
        } else {
            let len = usize::from(unit.u8(at + 1)?);
            let end = at + 2 + len;
            if end > range.end {
                return Err(NetError::Malformed(format!(
                    "IPv6 option {kind} at {at} runs past its header"
                )));
            }
            fields.push(unit.make_field("length", at + 1..at + 2, len as u64)?);
            if len > 0 {
                let data = unit.slice(at + 2..end)?;
                fields.push(unit.make_field("data", at + 2..end, hex(data))?);
            }
            end
        };
        options.push(unit.make_option(kind, at..end, &fields)?);
        at = end;
    }
    Ok(options)
}
