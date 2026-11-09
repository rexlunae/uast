use crate::address::hex;
use crate::internet::bits;
use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// The OSI network layer's connectionless protocols (obsolete), told apart
/// by their network layer protocol id: CLNP (ISO 8473) and ES-IS (ISO
/// 9542), its routing exchange between end and intermediate systems.
///
/// A CLNP PDU is its fixed part (header length, version, lifetime, the
/// segmentation, more-segments and error-report flags with the type, the
/// segment length and the checksum), the destination and source NSAPs,
/// the segmentation part when the PDU may be segmented, and options; its
/// data, a transport PDU or the header an error report returns, stays
/// bytes. An ES-IS PDU is the same fixed part with a holding time, then
/// an end system's addresses, an intermediate system's network entity
/// title, or a redirect's destination, subnetwork address and next hop.
/// A nonzero checksum is ISO's Fletcher sum over the header, and its
/// verdict is `checksum_valid`.
pub struct Clnp;

impl Dissector for Clnp {
    fn protocol(&self) -> GrammarName {
        "clnp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let nlpid = unit.u8(0)?;
        if nlpid != 0x81 && nlpid != 0x82 {
            return Err(NetError::Malformed(format!(
                "network layer protocol id {nlpid:#04x}"
            )));
        }
        unit.field("nlpid", 0..1, nlpid)?;
        let header = usize::from(unit.u8(1)?);
        unit.field("length_indicator", 1..2, header as u64)?;
        unit.slice(0..header)?;
        if header < 9 {
            return Err(NetError::Malformed(format!(
                "an OSI header of {header} bytes"
            )));
        }
        unit.field("version", 2..3, unit.u8(2)?)?;
        let esis = nlpid == 0x82;
        if esis {
            unit.field("reserved", 3..4, unit.u8(3)?)?;
        } else {
            unit.field("lifetime", 3..4, unit.u8(3)?)?;
        }
        let (_, flags) = unit.packed(
            "flags_type",
            4..5,
            &[
                ("segmentation_permitted", bits(0, 1)),
                ("more_segments", bits(1, 1)),
                ("error_report", bits(2, 1)),
                ("type", bits(3, 5)),
            ],
        )?;
        let kind = flags & 0x1F;
        let length = usize::from(unit.u16(5)?);
        unit.field(
            if esis {
                "holding_time"
            } else {
                "segment_length"
            },
            5..7,
            length as u64,
        )?;
        let checksum = unit.u16(7)?;
        unit.field("checksum", 7..9, checksum)?;
        if checksum != 0 {
            unit.attribute("checksum_valid", fletcher_valid(unit.slice(0..header)?));
        }
        let mut at = 9;
        if esis {
            match kind {
                2 => {
                    let count = unit.u8(at)?;
                    unit.field("source_address_count", at..at + 1, count)?;
                    at += 1;
                    for _ in 0..count {
                        at = nsap(unit, "source_address", at, header)?;
                    }
                }
                4 => at = nsap(unit, "network_entity_title", at, header)?,
                6 => {
                    at = nsap(unit, "destination_address", at, header)?;
                    at = nsap(unit, "subnetwork_address", at, header)?;
                    // A redirect to an end system gives no title: its length is zero.
                    at = nsap(unit, "network_entity_title", at, header)?;
                }
                _ => {
                    return Err(NetError::Malformed(format!("ES-IS type {kind}")));
                }
            }
        } else {
            at = nsap(unit, "destination_address", at, header)?;
            at = nsap(unit, "source_address", at, header)?;
            if flags & 0x80 != 0 && kind != 1 {
                unit.slice(at..at + 6)?;
                unit.field("data_unit_identifier", at..at + 2, unit.u16(at)?)?;
                unit.field("segment_offset", at + 2..at + 4, unit.u16(at + 2)?)?;
                unit.field("total_length", at + 4..at + 6, unit.u16(at + 4)?)?;
                at += 6;
            }
        }
        while at < header {
            let code = unit.u8(at)?;
            let size = usize::from(unit.u8(at + 1)?);
            let end = at + 2 + size;
            if end > header {
                return Err(NetError::Malformed(
                    "an OSI option overruns its header".into(),
                ));
            }
            let mut fields = vec![
                unit.make_field("code", at..at + 1, code)?,
                unit.make_field("length", at + 1..at + 2, size as u64)?,
            ];
            if size > 0 {
                fields.push(unit.make_field(
                    "value",
                    at + 2..end,
                    hex(unit.slice(at + 2..end)?),
                )?);
            }
            unit.option(code, at..end, &fields)?;
            at = end;
        }
        if esis {
            return Ok(Handoff::none());
        }
        // The segment length covers header and data; a link may pad after.
        let end = length.clamp(header, unit.len());
        if end < unit.len() {
            unit.trailer("padding", end..unit.len(), 0u8)?;
        }
        Ok(Handoff::opaque(header..end, PayloadReason::Undecoded))
    }
}

/// An address at `at` with its one-byte length, ending by `limit`, as a
/// field of its hexadecimal NSAP; returns where it ends.
fn nsap(unit: &mut UnitWriter<'_>, name: &str, at: usize, limit: usize) -> Result<usize, NetError> {
    let length = usize::from(unit.u8(at)?);
    let end = at + 1 + length;
    if end > limit {
        return Err(NetError::Malformed(format!(
            "an OSI {name} overruns its header"
        )));
    }
    unit.field(&format!("{name}_length"), at..at + 1, length as u64)?;
    if length > 0 {
        unit.field(name, at + 1..end, hex(unit.slice(at + 1..end)?))?;
    }
    Ok(end)
}

/// Whether ISO's Fletcher checksum over `header`, its checksum included,
/// sums to zero both ways (ISO 8473 Annex C).
fn fletcher_valid(header: &[u8]) -> bool {
    let (mut c0, mut c1) = (0u32, 0u32);
    for &byte in header {
        c0 = (c0 + u32::from(byte)) % 255;
        c1 = (c1 + c0) % 255;
    }
    c0 == 0 && c1 == 0
}
