use crate::link::tlv;
use crate::{BitRange, Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// The Link Layer Discovery Protocol (IEEE 802.1AB): a list of TLVs, each a
/// 7-bit type and a 9-bit length in one big-endian word, ending with type 0.
/// Port descriptions, system names and system descriptions are text.
pub struct Lldp;

impl Dissector for Lldp {
    fn protocol(&self) -> GrammarName {
        "lldp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut at = 0;
        while at + 2 <= unit.len() {
            let word = unit.u16(at)?;
            let kind = word >> 9;
            let len = usize::from(word & 0x01FF);
            let value = at + 2..at + 2 + len;
            unit.slice(value.clone())?;
            // Both share one word: the type its top seven bits, the length
            // (of the value alone) its low nine.
            let header = vec![
                unit.make_bit_field("type", at..at + 2, BitRange::new(0, 7).unwrap(), kind)?,
                unit.make_bit_field(
                    "length",
                    at..at + 2,
                    BitRange::new(7, 9).unwrap(),
                    len as u16,
                )?,
            ];
            tlv::option(
                unit,
                kind,
                at..value.end,
                header,
                value.clone(),
                matches!(kind, 4..=6),
            )?;
            at = value.end;
            if kind == 0 {
                break;
            }
        }
        if at < unit.len() {
            unit.trailer("padding", at..unit.len(), 0u8)?;
        }
        Ok(Handoff::none())
    }
}
