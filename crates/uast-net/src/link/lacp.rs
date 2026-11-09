use crate::link::tlv;
use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// The Link Aggregation Control Protocol, carried as slow-protocol subtype 1:
/// a version, then TLVs whose one-byte length counts the type and length
/// bytes too, ending with a terminator of type 0.
pub struct Lacp;

impl Dissector for Lacp {
    fn protocol(&self) -> GrammarName {
        "lacp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let subtype = unit.u8(0)?;
        unit.field("subtype", 0..1, subtype)?;
        if subtype != 1 {
            return Err(NetError::Malformed(format!(
                "slow protocol subtype {subtype} is not LACP"
            )));
        }
        unit.field("version", 1..2, unit.u8(1)?)?;
        let mut at = 2;
        while at + 2 <= unit.len() {
            let kind = unit.u8(at)?;
            let len = usize::from(unit.u8(at + 1)?);
            let end = if kind == 0 { at + 2 } else { at + len.max(2) };
            unit.slice(at..end)?;
            // The length counts the type and length bytes too.
            let header = vec![
                unit.make_field("type", at..at + 1, kind)?,
                unit.make_field("length", at + 1..at + 2, len as u8)?,
            ];
            tlv::option(unit, kind.into(), at..end, header, at + 2..end, false)?;
            at = end;
            if kind == 0 {
                break;
            }
        }
        if at < unit.len() {
            unit.trailer("reserved", at..unit.len(), 0u8)?;
        }
        Ok(Handoff::none())
    }
}
