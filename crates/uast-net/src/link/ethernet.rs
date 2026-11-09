use crate::address::mac;
use crate::{Demux, Dissector, EtherType, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// Ethernet: Ethernet II, where the field after the addresses is an EtherType,
/// and IEEE 802.3, where it is a length and an 802.2 LLC header follows — or,
/// in Novell's obsolete "raw 802.3", an IPX packet with no LLC at all, which
/// is told apart by IPX's all-ones checksum.
///
/// A frame shorter than 64 bytes is padded on the wire; an 802.3 length says
/// where the padding begins, and an Ethernet II frame leaves that to the
/// protocol inside it. Captures normally drop the frame check sequence, so
/// none is assumed.
pub struct Ethernet;

impl Dissector for Ethernet {
    fn protocol(&self) -> GrammarName {
        "ethernet".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("destination", 0..6, mac(unit.slice(0..6)?))?;
        unit.field("source", 6..12, mac(unit.slice(6..12)?))?;
        let value = unit.u16(12)?;
        let kind = EtherType(value);
        if !kind.is_length() {
            unit.field("ether_type", 12..14, value)?;
            return Ok(Handoff::to(14..unit.len(), Demux::EtherType(kind)));
        }
        length_coded(unit, 12, value)
    }
}

/// An 802.3 length where an EtherType would be, at `at`: the payload it
/// bounds is 802.2 LLC (or Novell's raw IPX, which begins `FF FF`), and what
/// is past it is padding. Ethernet and a VLAN tag both read it.
pub(crate) fn length_coded(
    unit: &mut UnitWriter<'_>,
    at: usize,
    value: u16,
) -> Result<Handoff, NetError> {
    let start = at + 2;
    unit.field("length", at..start, value)?;
    let end = start + usize::from(value);
    if end > unit.len() {
        return Err(NetError::Truncated {
            offset: start,
            needed: usize::from(value),
            available: unit.len() - start,
        });
    }
    if end < unit.len() {
        unit.trailer("padding", end..unit.len(), 0u8)?;
    }
    let inner = if unit.slice(start..(start + 2).min(end))? == [0xFF, 0xFF] {
        "ipx"
    } else {
        "llc"
    };
    Ok(Handoff::to(
        start..end,
        Demux::Grammar(inner.parse().expect("listed")),
    ))
}
