use crate::internet::bits;
use crate::wire::{bytes, number, packed, text, uint};
use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// CoAP (RFC 7252) over UDP: the version, type and token length, the code
/// as a class and detail (`2.05`), the message id and token, then options,
/// each an option numbered by the deltas before it — text for URI parts,
/// locations and proxies, numbers for content formats, ages, observation,
/// blocks and sizes, bytes otherwise — and, after a 0xFF marker, the
/// payload, kept as data.
pub struct Coap;

impl Dissector for Coap {
    fn protocol(&self) -> GrammarName {
        "coap".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let first = unit.u8(0)?;
        if first >> 6 != 1 {
            return Err(NetError::Malformed(format!("CoAP version {}", first >> 6)));
        }
        let token = usize::from(first & 0x0F);
        if token > 8 {
            return Err(NetError::Malformed(format!(
                "a CoAP token of {token} bytes"
            )));
        }
        unit.packed(
            "header",
            0..1,
            &[
                ("version", bits(0, 2)),
                ("type", bits(2, 2)),
                ("token_length", bits(4, 4)),
            ],
        )?;
        let code = unit.u8(1)?;
        unit.field("code", 1..2, format!("{}.{:02}", code >> 5, code & 0x1F))?;
        unit.field("message_id", 2..4, unit.u16(2)?)?;
        let mut at = 4 + token;
        if token > 0 {
            unit.field("token", 4..at, crate::address::hex(unit.slice(4..at)?))?;
        }
        let len = unit.len();
        let mut option = 0u32;
        while at < len {
            let byte = unit.u8(at)?;
            if byte == 0xFF {
                unit.field("payload_marker", at..at + 1, 0xFFu8)?;
                if at + 1 == len {
                    return Err(NetError::Malformed(
                        "a CoAP payload marker before nothing".into(),
                    ));
                }
                return Ok(Handoff::opaque(at + 1..len, PayloadReason::Data));
            }
            let head = at..at + 1;
            let nibbles = [
                unit.make_bit_field("delta", head.clone(), bits(0, 4), byte >> 4)?,
                unit.make_bit_field("length", head.clone(), bits(4, 4), byte & 0x0F)?,
            ];
            let mut fields = vec![packed(unit, "option_header", head, byte.into(), &nibbles)?];
            let (delta, after_delta) = extended(unit, byte >> 4, at + 1)?;
            if after_delta > at + 1 {
                let raw = uint(unit, at + 1, after_delta - at - 1)?;
                fields.push(unit.make_field("extended_delta", at + 1..after_delta, raw)?);
            }
            let (length, next) = extended(unit, byte & 0x0F, after_delta)?;
            if next > after_delta {
                let raw = uint(unit, after_delta, next - after_delta)?;
                fields.push(unit.make_field("extended_length", after_delta..next, raw)?);
            }
            let end = next + length as usize;
            unit.slice(next..end)?;
            option += delta;
            let numeric = matches!(option, 6 | 7 | 12 | 14 | 17 | 23 | 27 | 28 | 60);
            if length == 0 && numeric {
                // Zero is written as no bytes at all.
                fields.push(unit.make_field("value", next..next, 0u8)?);
            } else if length > 0 {
                fields.push(match option {
                    1 | 3 | 8 | 11 | 15 | 20 | 35 | 39 => text(unit, "value", next..end)?,
                    _ if numeric && length <= 4 => number(unit, "value", next, length as usize)?.0,
                    _ => bytes(unit, "value", next..end)?,
                });
            }
            unit.option(option, at..end, &fields)?;
            at = end;
        }
        Ok(Handoff::none())
    }
}

/// An option's delta or length from its nibble and the extended bytes 13
/// and 14 call for: the value and where it ends.
fn extended(unit: &UnitWriter<'_>, nibble: u8, at: usize) -> Result<(u32, usize), NetError> {
    Ok(match nibble {
        13 => (unit.u8(at)? as u32 + 13, at + 1),
        14 => (uint(unit, at, 2)? as u32 + 269, at + 2),
        15 => return Err(NetError::Malformed("a CoAP option nibble of 15".into())),
        _ => (u32::from(nibble), at),
    })
}
