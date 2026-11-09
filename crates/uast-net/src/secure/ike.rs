use super::ike_payloads::{body, name};
use crate::internet::bits;
use crate::wire::{number, packed, uint};
use crate::{
    Demux, Dissector, FieldValue, Handoff, NetError, PayloadReason, PortNumber, UnitWriter,
};
use uast_core::{Grammar, GrammarName, WireNode};

/// IKE: ISAKMP and IKEv1 (RFC 2408, 2409) and IKEv2 (RFC 7296), on UDP
/// port 500 and, behind NAT, port 4500 (RFC 3948).
///
/// The header's two SPIs, next payload, version, exchange type, flags,
/// message id and length come first; then the chain of payloads, each an
/// option whose kind is its type, holding its next-payload field, its
/// length and its contents: proposals and transforms, key exchange data,
/// identities, certificates read as X.509, nonces, notifications,
/// deletions, vendor ids, traffic selectors and configuration attributes.
/// An IKEv2 Encrypted payload, and everything after the header of an IKEv1
/// message whose encryption flag is set, is sealed.
///
/// On port 4500 IKE follows four zero bytes, the non-ESP marker; a single
/// 0xFF byte is a NAT keepalive; and anything else is ESP, which is handed
/// on. Port 500 carries only IKE, so bytes there that are not IKE are
/// refused.
pub struct Ike;

impl Dissector for Ike {
    fn protocol(&self) -> GrammarName {
        "ike".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let len = unit.len();
        // Port 4500 carries ESP and keepalives beside IKE; port 500 only IKE.
        // Read with no ports, the bytes say which.
        let shared = unit
            .ports()
            .is_none_or(|ports| ports.contains(&PortNumber(4500)));
        if shared && len == 1 && unit.u8(0)? == 0xFF {
            unit.field("nat_keepalive", 0..1, 0xFFu8)?;
            return Ok(Handoff::none());
        }
        let mut at = 0;
        if shared && len >= 4 && unit.u32(0)? == 0 {
            unit.field("non_esp_marker", 0..4, 0u32)?;
            at = 4;
        } else if shared && !opens_ike(unit) {
            // UDP-encapsulated ESP: an SPI is never zero.
            let esp = Grammar::new("esp".parse().expect("listed"));
            return Ok(Handoff::to(0..len, Demux::Grammar(esp)));
        }
        let version = unit.u8(at + 17)?;
        let major = version >> 4;
        let length = uint(unit, at + 24, 4)?;
        let end = at + length as usize;
        if !matches!(major, 1 | 2) || length < 28 || end > len {
            return Err(NetError::Malformed(format!(
                "no IKE message has version {version:#04x} and length {length}"
            )));
        }
        unit.field(
            "initiator_spi",
            at..at + 8,
            crate::address::hex(unit.slice(at..at + 8)?),
        )?;
        unit.field(
            "responder_spi",
            at + 8..at + 16,
            crate::address::hex(unit.slice(at + 8..at + 16)?),
        )?;
        let first = unit.u8(at + 16)?;
        unit.field("next_payload", at + 16..at + 17, first)?;
        unit.packed(
            "version",
            at + 17..at + 18,
            &[("major_version", bits(0, 4)), ("minor_version", bits(4, 4))],
        )?;
        unit.field("exchange_type", at + 18..at + 19, unit.u8(at + 18)?)?;
        let flags: &[(&str, _)] = if major == 1 {
            &[
                ("authentication_only", bits(5, 1)),
                ("commit", bits(6, 1)),
                ("encryption", bits(7, 1)),
            ]
        } else {
            &[
                ("response", bits(2, 1)),
                ("version", bits(3, 1)),
                ("initiator", bits(4, 1)),
            ]
        };
        let (_, flags) = unit.packed("flags", at + 19..at + 20, flags)?;
        unit.field("message_id", at + 20..at + 24, unit.u32(at + 20)?)?;
        unit.field("length", at + 24..at + 28, length)?;
        let start = at + 28;
        if end < len {
            unit.trailer(
                "extra",
                end..len,
                crate::address::hex(unit.slice(end..len)?),
            )?;
        }
        if major == 1 && flags & 0x01 != 0 {
            return Ok(Handoff::opaque(start..end, PayloadReason::Encrypted));
        }
        let mut kind = first;
        let mut cursor = start;
        while kind != 0 {
            if cursor + 4 > end {
                return Err(NetError::Malformed(format!(
                    "IKE names payload {kind} at {cursor}, past the message's end"
                )));
            }
            let (next_field, next) = number(unit, "next_payload", cursor, 1)?;
            let flags_field = if major == 2 {
                let range = cursor + 1..cursor + 2;
                let byte = unit.u8(cursor + 1)?;
                let subfields = [
                    unit.make_bit_field("critical", range.clone(), bits(0, 1), byte & 0x80 != 0)?,
                    unit.make_bit_field("reserved", range.clone(), bits(1, 7), byte & 0x7F)?,
                ];
                packed(unit, "flags", range, byte.into(), &subfields)?
            } else {
                number(unit, "reserved", cursor + 1, 1)?.0
            };
            let (length_field, length) = number(unit, "payload_length", cursor + 2, 2)?;
            let finish = cursor + length as usize;
            if length < 4 || finish > end {
                return Err(NetError::Malformed(format!(
                    "an IKE payload of {length} bytes at {cursor}"
                )));
            }
            let mut fields = vec![next_field, flags_field, length_field];
            let contents = cursor + 4..finish;
            match (major, kind) {
                // Encrypted and Authenticated, and its fragments (RFC 7383).
                (2, 46 | 53) => {
                    let mut sealed = contents.start;
                    if kind == 53 {
                        fields.push(number(unit, "fragment_number", sealed, 2)?.0);
                        fields.push(number(unit, "total_fragments", sealed + 2, 2)?.0);
                        sealed += 4;
                    }
                    if sealed < finish {
                        fields.push(unit.make_payload(
                            sealed..finish,
                            PayloadReason::Encrypted,
                            None,
                        )?);
                    }
                }
                _ if contents.is_empty() => {}
                _ => fields.extend(body(unit, major, kind, contents)?),
            }
            let option = unit.node(
                WireNode::Option,
                cursor..finish,
                vec![
                    ("kind", FieldValue::from(kind)),
                    ("name", FieldValue::Text(name(major, kind).into())),
                ],
                &fields,
            )?;
            unit.push_option(option, cursor..finish);
            cursor = finish;
            // The Encrypted payload's next-payload field names the first
            // payload sealed inside it, and it is the last in the chain.
            if major == 2 && matches!(kind, 46 | 53) {
                break;
            }
            kind = next as u8;
        }
        if cursor < end {
            return Err(NetError::Malformed(format!(
                "IKE payloads end at {cursor}, and the message at {end}"
            )));
        }
        Ok(Handoff::none())
    }
}

/// Whether the bytes open with an IKE header: a nonzero initiator SPI, a
/// version of 1.0 or 2.0, and a length that fits.
fn opens_ike(unit: &UnitWriter<'_>) -> bool {
    let (Ok(version), Ok(length)) = (unit.u8(17), unit.u32(24)) else {
        return false;
    };
    matches!(version, 0x10 | 0x20) && length as usize <= unit.len() && length >= 28
}
