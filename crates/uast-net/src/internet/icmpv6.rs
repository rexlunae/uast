use super::bits;
use crate::address::{hex, ipv6, mac};
use crate::{Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter, internet_checksum};
use std::ops::Range;
use uast_core::GrammarName;

/// ICMPv6 (RFC 4443): a type, a code and a checksum, then the message.
///
/// Errors quote as much of the offending IPv6 packet as fits, read as IPv6.
/// Neighbor discovery (RFC 4861) messages end in options of eight-byte units:
/// link-layer addresses, prefix information, the MTU. Multicast listener
/// discovery (RFC 2710) names a multicast address. The checksum covers a
/// pseudo-header from the enclosing IPv6 packet; when that packet is there
/// and the message is whole, its verdict is `checksum_valid`.
pub struct Icmpv6;

impl Dissector for Icmpv6 {
    fn protocol(&self) -> GrammarName {
        "icmpv6".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let kind = unit.u8(0)?;
        unit.field("type", 0..1, kind)?;
        unit.field("code", 1..2, unit.u8(1)?)?;
        unit.field("checksum", 2..4, unit.u16(2)?)?;
        if let Some(endpoints) = unit.endpoints()
            && endpoints.length == unit.len()
        {
            let pseudo = endpoints.pseudo_header(58, unit.len());
            let valid = internet_checksum(&[&pseudo, unit.bytes()]) == 0;
            unit.attribute("checksum_valid", valid);
        }
        let none = || Handoff::opaque(0..0, PayloadReason::Data);
        Ok(match kind {
            1 | 3 => {
                unit.field("unused", 4..8, unit.u32(4)?)?;
                quoted(unit)
            }
            2 => {
                unit.field("mtu", 4..8, unit.u32(4)?)?;
                quoted(unit)
            }
            4 => {
                unit.field("pointer", 4..8, unit.u32(4)?)?;
                quoted(unit)
            }
            128 | 129 => {
                unit.field("identifier", 4..6, unit.u16(4)?)?;
                unit.field("sequence", 6..8, unit.u16(6)?)?;
                Handoff::opaque(8..unit.len(), PayloadReason::Data)
            }
            // Multicast listener query, report and done.
            130..=132 => {
                unit.field("maximum_response_delay", 4..6, unit.u16(4)?)?;
                unit.field("reserved", 6..8, unit.u16(6)?)?;
                address(unit, "multicast_address", 8)?;
                Handoff::opaque(24..unit.len(), PayloadReason::Data)
            }
            // Router solicitation.
            133 => {
                unit.field("reserved", 4..8, unit.u32(4)?)?;
                discovery_options(unit, 8..unit.len())?;
                none()
            }
            // Router advertisement.
            134 => {
                unit.field("current_hop_limit", 4..5, unit.u8(4)?)?;
                unit.packed(
                    "flags",
                    5..6,
                    &[
                        ("managed", bits(0, 1)),
                        ("other", bits(1, 1)),
                        ("reserved", bits(2, 6)),
                    ],
                )?;
                unit.field("router_lifetime", 6..8, unit.u16(6)?)?;
                unit.field("reachable_time", 8..12, unit.u32(8)?)?;
                unit.field("retransmit_timer", 12..16, unit.u32(12)?)?;
                discovery_options(unit, 16..unit.len())?;
                none()
            }
            // Neighbor solicitation.
            135 => {
                unit.field("reserved", 4..8, unit.u32(4)?)?;
                address(unit, "target", 8)?;
                discovery_options(unit, 24..unit.len())?;
                none()
            }
            // Neighbor advertisement.
            136 => {
                unit.packed(
                    "flags",
                    4..8,
                    &[
                        ("router", bits(0, 1)),
                        ("solicited", bits(1, 1)),
                        ("override", bits(2, 1)),
                        ("reserved", bits(3, 29)),
                    ],
                )?;
                address(unit, "target", 8)?;
                discovery_options(unit, 24..unit.len())?;
                none()
            }
            // Redirect.
            137 => {
                unit.field("reserved", 4..8, unit.u32(4)?)?;
                address(unit, "target", 8)?;
                address(unit, "destination", 24)?;
                discovery_options(unit, 40..unit.len())?;
                none()
            }
            _ => {
                unit.field("rest_of_header", 4..8, unit.u32(4)?)?;
                Handoff::opaque(8..unit.len(), PayloadReason::Data)
            }
        })
    }
}

fn address(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<(), NetError> {
    let text = ipv6(unit.slice(at..at + 16)?).expect("16 bytes");
    unit.field(name, at..at + 16, text)?;
    Ok(())
}

/// The start of the packet an error is about, which is IPv6.
fn quoted(unit: &UnitWriter<'_>) -> Handoff {
    Handoff::to(
        8..unit.len(),
        Demux::Grammar("ipv6".parse().expect("listed")),
    )
}

/// Neighbor discovery options: a type, a length in eight-byte units counting
/// both, and the rest.
fn discovery_options(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<(), NetError> {
    let mut at = range.start;
    while at < range.end {
        let kind = unit.u8(at)?;
        let units = usize::from(unit.u8(at + 1)?);
        let end = at + units * 8;
        if units == 0 || end > range.end {
            return Err(NetError::Malformed(format!(
                "neighbor discovery option {kind} at {at} is {units} units long"
            )));
        }
        let mut fields = vec![
            unit.make_field("type", at..at + 1, kind)?,
            unit.make_field("length", at + 1..at + 2, units as u64)?,
        ];
        let body = at + 2;
        match kind {
            // Source and target link-layer address.
            1 | 2 => {
                let bytes = unit.slice(body..end)?;
                fields.push(unit.make_field("link_layer_address", body..end, mac(bytes))?);
            }
            3 if units == 4 => {
                fields.push(unit.make_field("prefix_length", body..body + 1, unit.u8(body)?)?);
                let flags = unit.u8(body + 1)?;
                for (name, offset, width, value) in [
                    ("on_link", 0, 1, flags >> 7),
                    ("autonomous", 1, 1, (flags >> 6) & 1),
                    ("reserved", 2, 6, flags & 0x3F),
                ] {
                    fields.push(unit.make_bit_field(
                        name,
                        body + 1..body + 2,
                        bits(offset, width),
                        value,
                    )?);
                }
                fields.push(unit.make_field(
                    "valid_lifetime",
                    at + 4..at + 8,
                    unit.u32(at + 4)?,
                )?);
                fields.push(unit.make_field(
                    "preferred_lifetime",
                    at + 8..at + 12,
                    unit.u32(at + 8)?,
                )?);
                fields.push(unit.make_field("reserved2", at + 12..at + 16, unit.u32(at + 12)?)?);
                let prefix = ipv6(unit.slice(at + 16..at + 32)?).expect("16 bytes");
                fields.push(unit.make_field("prefix", at + 16..at + 32, prefix)?);
            }
            5 if units == 1 => {
                fields.push(unit.make_field("reserved", body..body + 2, unit.u16(body)?)?);
                fields.push(unit.make_field("mtu", at + 4..at + 8, unit.u32(at + 4)?)?);
            }
            _ => {
                let bytes = unit.slice(body..end)?;
                fields.push(unit.make_field("data", body..end, hex(bytes))?);
            }
        }
        unit.option(kind, at..end, &fields)?;
        at = end;
    }
    Ok(())
}
