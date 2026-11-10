use super::bits;
use crate::address::{hex, ipv4};
use crate::{Dissector, Handoff, NetError, UnitWriter, internet_checksum};
use uast_core::GrammarName;

/// IGMP, all three versions, told apart by type and length as RFC 3376 says:
/// an eight-byte query or report is version 1 (RFC 1112) or 2 (RFC 2236), a
/// longer query is version 3, and a version 3 report lists group records,
/// each with its sources. The checksum covers the whole message; its verdict
/// is `checksum_valid`.
pub struct Igmp;

impl Dissector for Igmp {
    fn protocol(&self) -> GrammarName {
        "igmp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let kind = unit.u8(0)?;
        unit.field("type", 0..1, kind)?;
        unit.slice(0..8)?;
        unit.attribute("checksum_valid", internet_checksum(&[unit.bytes()]) == 0);
        if kind == 0x22 {
            unit.field("reserved", 1..2, unit.u8(1)?)?;
            unit.field("checksum", 2..4, unit.u16(2)?)?;
            unit.field("reserved2", 4..6, unit.u16(4)?)?;
            let records = unit.u16(6)?;
            unit.field("record_count", 6..8, records)?;
            let mut at = 8;
            for _ in 0..records {
                at = record(unit, at)?;
            }
            return rest(unit, at);
        }
        unit.field("max_response_time", 1..2, unit.u8(1)?)?;
        unit.field("checksum", 2..4, unit.u16(2)?)?;
        group(unit, "group_address", 4)?;
        if kind != 0x11 || unit.len() < 12 {
            return rest(unit, 8);
        }
        unit.packed(
            "flags",
            8..9,
            &[
                ("reserved", bits(0, 4)),
                ("suppress_router_processing", bits(4, 1)),
                ("robustness", bits(5, 3)),
            ],
        )?;
        unit.field("query_interval_code", 9..10, unit.u8(9)?)?;
        let sources = usize::from(unit.u16(10)?);
        unit.field("source_count", 10..12, sources as u64)?;
        for index in 0..sources {
            group(unit, "source", 12 + index * 4)?;
        }
        rest(unit, 12 + sources * 4)
    }
}

fn group(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<(), NetError> {
    let text = ipv4(unit.slice(at..at + 4)?).expect("4 bytes");
    unit.field(name, at..at + 4, text)?;
    Ok(())
}

/// One version 3 group record: its type, auxiliary length, sources and group,
/// as an option holding them. Returns where the next begins.
fn record(unit: &mut UnitWriter<'_>, at: usize) -> Result<usize, NetError> {
    let kind = unit.u8(at)?;
    let aux = usize::from(unit.u8(at + 1)?) * 4;
    let sources = usize::from(unit.u16(at + 2)?);
    let end = at + 8 + sources * 4 + aux;
    unit.slice(at..end)?;
    let mut fields = vec![
        unit.make_field("record_type", at..at + 1, kind)?,
        unit.make_field("aux_data_length", at + 1..at + 2, (aux / 4) as u64)?,
        unit.make_field("source_count", at + 2..at + 4, sources as u64)?,
        unit.make_field(
            "multicast_address",
            at + 4..at + 8,
            ipv4(unit.slice(at + 4..at + 8)?).expect("4 bytes"),
        )?,
    ];
    for index in 0..sources {
        let start = at + 8 + index * 4;
        let text = ipv4(unit.slice(start..start + 4)?).expect("4 bytes");
        fields.push(unit.make_field("source", start..start + 4, text)?);
    }
    if aux > 0 {
        let start = end - aux;
        fields.push(unit.make_field("aux_data", start..end, hex(unit.slice(start..end)?))?);
    }
    unit.option(kind, at..end, &fields)?;
    Ok(end)
}

/// Whatever follows the message, which IGMP gives no meaning.
fn rest(unit: &mut UnitWriter<'_>, at: usize) -> Result<Handoff, NetError> {
    if at < unit.len() {
        let bytes = unit.slice(at..unit.len())?;
        unit.trailer("extra", at..unit.len(), hex(bytes))?;
    }
    Ok(Handoff::none())
}
