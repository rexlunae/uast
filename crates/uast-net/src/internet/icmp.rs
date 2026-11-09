use crate::address::ipv4;
use crate::{Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter, internet_checksum};
use uast_core::GrammarName;

/// ICMP (RFC 792): a type, a code and a checksum, then four bytes whose
/// meaning the type gives, then either data or — for an error — the IPv4
/// header and first eight bytes of the packet that caused it, read as IPv4.
///
/// The obsolete information, timestamp and address mask messages (RFC 950)
/// are read too. The checksum covers the whole message; its verdict is
/// `checksum_valid`.
pub struct Icmp;

impl Dissector for Icmp {
    fn protocol(&self) -> GrammarName {
        "icmp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let kind = unit.u8(0)?;
        unit.field("type", 0..1, kind)?;
        unit.field("code", 1..2, unit.u8(1)?)?;
        unit.field("checksum", 2..4, unit.u16(2)?)?;
        unit.slice(4..8)?;
        unit.attribute("checksum_valid", internet_checksum(&[unit.bytes()]) == 0);
        let rest = 8..unit.len();
        let data = |range| Handoff::opaque(range, PayloadReason::Data);
        Ok(match kind {
            // Echo reply and request; information reply and request.
            0 | 8 | 15 | 16 => {
                identifier_sequence(unit)?;
                data(rest)
            }
            // Destination unreachable; RFC 1191: one that could not fragment
            // says the next hop's MTU.
            3 if unit.u8(1)? == 4 => {
                unit.field("unused", 4..6, unit.u16(4)?)?;
                unit.field("next_hop_mtu", 6..8, unit.u16(6)?)?;
                quoted(rest)
            }
            // Destination unreachable, source quench, time exceeded.
            3 | 4 | 11 => {
                unit.field("unused", 4..8, unit.u32(4)?)?;
                quoted(rest)
            }
            5 => {
                unit.field("gateway", 4..8, ipv4(unit.slice(4..8)?).expect("4 bytes"))?;
                quoted(rest)
            }
            12 => {
                unit.field("pointer", 4..5, unit.u8(4)?)?;
                unit.field("unused", 5..8, u64::from(unit.u32(4)? & 0x00FF_FFFF))?;
                quoted(rest)
            }
            // Router advertisement (RFC 1256): entries of `entry_size` words.
            9 => {
                let count = usize::from(unit.u8(4)?);
                let size = usize::from(unit.u8(5)?) * 4;
                unit.field("address_count", 4..5, count as u64)?;
                unit.field("entry_size", 5..6, (size / 4) as u64)?;
                unit.field("lifetime", 6..8, unit.u16(6)?)?;
                if size < 8 {
                    return Err(NetError::Malformed(format!(
                        "router advertisement entries of {size} bytes"
                    )));
                }
                let mut at = 8;
                for _ in 0..count {
                    let address = ipv4(unit.slice(at..at + 4)?).expect("4 bytes");
                    unit.field("router_address", at..at + 4, address)?;
                    unit.field("preference", at + 4..at + 8, unit.u32(at + 4)?)?;
                    if size > 8 {
                        let extra = unit.slice(at + 8..at + size)?;
                        unit.field("extension", at + 8..at + size, crate::address::hex(extra))?;
                    }
                    at += size;
                }
                data(at..unit.len())
            }
            13 | 14 => {
                identifier_sequence(unit)?;
                for (index, name) in ["originate", "receive", "transmit"].into_iter().enumerate() {
                    let at = 8 + index * 4;
                    unit.field(name, at..at + 4, unit.u32(at)?)?;
                }
                data(20..unit.len())
            }
            17 | 18 => {
                identifier_sequence(unit)?;
                unit.field(
                    "address_mask",
                    8..12,
                    ipv4(unit.slice(8..12)?).expect("4 bytes"),
                )?;
                data(12..unit.len())
            }
            _ => {
                unit.field("rest_of_header", 4..8, unit.u32(4)?)?;
                data(rest)
            }
        })
    }
}

fn identifier_sequence(unit: &mut UnitWriter<'_>) -> Result<(), NetError> {
    unit.field("identifier", 4..6, unit.u16(4)?)?;
    unit.field("sequence", 6..8, unit.u16(6)?)?;
    Ok(())
}

/// The start of the packet an error is about, which is IPv4.
fn quoted(range: std::ops::Range<usize>) -> Handoff {
    Handoff::to(range, Demux::Grammar("ipv4".parse().expect("listed")))
}
