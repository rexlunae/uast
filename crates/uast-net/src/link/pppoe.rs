use crate::address::hex;
use crate::{BitRange, Demux, Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// PPP over Ethernet: a version and type, a code, a session id and a length.
/// Code zero is a session frame carrying a PPP protocol field and its payload;
/// the other codes are the discovery stage, whose payload is a list of tags.
pub struct Pppoe;

impl Dissector for Pppoe {
    fn protocol(&self) -> GrammarName {
        "pppoe".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.packed(
            "version_type",
            0..1,
            &[
                ("version", BitRange::new(0, 4).unwrap()),
                ("type", BitRange::new(4, 4).unwrap()),
            ],
        )?;
        let code = unit.u8(1)?;
        unit.field("code", 1..2, code)?;
        unit.field("session_id", 2..4, unit.u16(2)?)?;
        let length = usize::from(unit.u16(4)?);
        unit.field("length", 4..6, length as u16)?;
        let end = 6 + length;
        unit.slice(6..end)?;
        if end < unit.len() {
            unit.trailer("padding", end..unit.len(), 0u8)?;
        }
        if code == 0 {
            return Ok(Handoff::to(
                6..end,
                Demux::Grammar("ppp".parse().expect("listed")),
            ));
        }
        let mut at = 6;
        while at + 4 <= end {
            let kind = unit.u16(at)?;
            let len = usize::from(unit.u16(at + 2)?);
            let value = at + 4..at + 4 + len;
            if value.end > end {
                return Err(NetError::Malformed(format!(
                    "tag at {at} runs past the payload"
                )));
            }
            let mut fields = vec![
                unit.make_field("type", at..at + 2, kind)?,
                unit.make_field("length", at + 2..at + 4, len as u16)?,
            ];
            if len > 0 {
                let bytes = unit.slice(value.clone())?;
                let text = match std::str::from_utf8(bytes) {
                    Ok(text) if kind == 0x0101 || kind == 0x0102 => text.to_string(),
                    _ => hex(bytes),
                };
                fields.push(unit.make_field("value", value.clone(), text)?);
            }
            unit.option(kind, at..value.end, &fields)?;
            at = value.end;
        }
        if at < end {
            return Err(NetError::Malformed(format!(
                "{} bytes at {at} are too few for a tag",
                end - at
            )));
        }
        Ok(Handoff::none())
    }
}
