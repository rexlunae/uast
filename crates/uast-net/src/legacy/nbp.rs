use crate::internet::bits;
use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::{GrammarName, NodeId};

/// AppleTalk's Name Binding Protocol (obsolete): a function — broadcast
/// request, lookup, lookup reply or forward request — and a tuple count
/// packed in one byte, the NBP id, then the tuples, each an entity's
/// network, node, socket and enumerator and its object, type and zone as
/// Pascal strings. Each tuple is an option numbered by its enumerator.
pub struct Nbp;

impl Dissector for Nbp {
    fn protocol(&self) -> GrammarName {
        "nbp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, head) = unit.packed(
            "function_count",
            0..1,
            &[("function", bits(0, 4)), ("tuple_count", bits(4, 4))],
        )?;
        if !(1..=4).contains(&(head >> 4)) {
            return Err(NetError::Malformed(format!("NBP function {}", head >> 4)));
        }
        unit.field("nbp_id", 1..2, unit.u8(1)?)?;
        let mut at = 2;
        for _ in 0..head & 0x0F {
            let start = at;
            unit.slice(at..at + 5)?;
            let mut fields = vec![
                unit.make_field("network", at..at + 2, unit.u16(at)?)?,
                unit.make_field("node", at + 2..at + 3, unit.u8(at + 2)?)?,
                unit.make_field("socket", at + 3..at + 4, unit.u8(at + 3)?)?,
                unit.make_field("enumerator", at + 4..at + 5, unit.u8(at + 4)?)?,
            ];
            at += 5;
            for name in ["object", "type", "zone"] {
                let (node, next) = pascal(unit, name, at)?;
                fields.push(node);
                at = next;
            }
            let enumerator = unit.u8(start + 4)?;
            unit.option(enumerator, start..at, &fields)?;
        }
        if at < unit.len() {
            return Err(NetError::Malformed("bytes after NBP's tuples".into()));
        }
        Ok(Handoff::none())
    }
}

/// A Pascal string at `at`: a length byte and that many bytes of Mac OS
/// Roman text.
fn pascal(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<(NodeId, usize), NetError> {
    let length = usize::from(unit.u8(at)?);
    let end = at + 1 + length;
    let text = super::mac_roman::mac_roman(unit.slice(at + 1..end)?);
    let mut children = vec![unit.make_field("length", at..at + 1, length as u64)?];
    if length > 0 {
        children.push(unit.make_field("value", at + 1..end, text)?);
    }
    Ok((crate::wire::group(unit, name, at..end, &children)?, end))
}
