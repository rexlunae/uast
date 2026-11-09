use crate::address::{hex, ipv4};
use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// RADIUS (RFC 2865, 2866): a code, an identifier, a length and a 16-byte
/// authenticator, then attributes, each a type, a length counting both, and
/// a value — text for names and messages, an address for NAS and framed
/// addresses, a number for ports and times, and a vendor id and data for a
/// vendor-specific attribute. Bytes past the length are padding.
pub struct Radius;

impl Dissector for Radius {
    fn protocol(&self) -> GrammarName {
        "radius".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("code", 0..1, unit.u8(0)?)?;
        unit.field("identifier", 1..2, unit.u8(1)?)?;
        let length = usize::from(unit.u16(2)?);
        unit.field("length", 2..4, length as u64)?;
        if !(20..=4096).contains(&length) || length > unit.len() {
            return Err(NetError::Malformed(format!("RADIUS length {length}")));
        }
        unit.field("authenticator", 4..20, hex(unit.slice(4..20)?))?;
        let mut at = 20;
        while at < length {
            let kind = unit.u8(at)?;
            let size = usize::from(unit.u8(at + 1)?);
            if size < 2 || at + size > length {
                return Err(NetError::Malformed(format!(
                    "RADIUS attribute {kind} at {at} has length {size}"
                )));
            }
            let value = at + 2..at + size;
            let bytes = unit.slice(value.clone())?;
            let mut fields = vec![
                unit.make_field("type", at..at + 1, kind)?,
                unit.make_field("length", at + 1..at + 2, size as u64)?,
            ];
            if !value.is_empty() {
                let node = match (kind, bytes.len()) {
                    // User-Name, Reply-Message, Called- and Calling-Station-Id, NAS-Identifier.
                    (1 | 18 | 30 | 31 | 32, _) => unit.make_field(
                        "value",
                        value.clone(),
                        String::from_utf8_lossy(bytes).into_owned(),
                    )?,
                    // NAS-IP-Address, Framed-IP-Address.
                    (4 | 8, 4) => {
                        unit.make_field("value", value.clone(), ipv4(bytes).expect("4 bytes"))?
                    }
                    // NAS-Port, Service-Type, Framed-Protocol, Session-Timeout, Acct-Status-Type.
                    (5 | 6 | 7 | 27 | 40, 4) => {
                        unit.make_field("value", value.clone(), unit.u32(value.start)?)?
                    }
                    (26, len) if len >= 4 => {
                        let vendor = unit.make_field(
                            "vendor_id",
                            value.start..value.start + 4,
                            unit.u32(value.start)?,
                        )?;
                        fields.push(vendor);
                        let data = value.start + 4..value.end;
                        unit.make_field("data", data.clone(), hex(unit.slice(data)?))?
                    }
                    _ => unit.make_field("value", value.clone(), hex(bytes))?,
                };
                fields.push(node);
            }
            unit.option(kind, at..at + size, &fields)?;
            at += size;
        }
        if length < unit.len() {
            unit.trailer("padding", length..unit.len(), 0u8)?;
        }
        Ok(Handoff::none())
    }
}
