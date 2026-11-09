use super::tokens;
use crate::{Dissector, FieldValue, Handoff, NetError, UnitWriter};
use uast_core::{GrammarName, NodeId, WireNode};

/// Telnet (RFC 854): text, with commands introduced by IAC (255) — option
/// negotiation (WILL, WON'T, DO, DON'T and the option), subnegotiation
/// (SB, the option, its data, IAC SE), and the one-byte commands — anywhere
/// in it. The text is tokens; each command sequence is a field holding the
/// `command` (IAC and the command byte), the `option`, and a subnegotiation's
/// `data` and closing `end`.
pub struct Telnet;

const IAC: u8 = 255;
const SB: u8 = 250;
const SE: u8 = 240;

impl Dissector for Telnet {
    fn protocol(&self) -> GrammarName {
        "telnet".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let bytes = unit.bytes();
        let mut children: Vec<NodeId> = Vec::new();
        let mut text_start = 0;
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at] != IAC {
                at += 1;
                continue;
            }
            if text_start < at {
                children.extend(tokens(unit, text_start..at)?);
            }
            let command = unit.u8(at + 1)?;
            let mut parts = vec![unit.make_field("command", at..at + 2, command)?];
            let (name, end) = match command {
                // IAC IAC is the data byte 255.
                IAC => ("escaped_iac", at + 2),
                251..=254 => {
                    parts.push(unit.make_field("option", at + 2..at + 3, unit.u8(at + 2)?)?);
                    ("negotiation", at + 3)
                }
                SB => {
                    parts.push(unit.make_field("option", at + 2..at + 3, unit.u8(at + 2)?)?);
                    let close = (at + 3..bytes.len().saturating_sub(1))
                        .find(|&i| bytes[i] == IAC && bytes[i + 1] == SE)
                        .ok_or(NetError::Truncated {
                            offset: at,
                            needed: 2,
                            available: bytes.len() - at,
                        })?;
                    if close > at + 3 {
                        let data = crate::address::hex(&bytes[at + 3..close]);
                        parts.push(unit.make_field("data", at + 3..close, data)?);
                    }
                    parts.push(unit.make_field("end", close..close + 2, SE)?);
                    ("subnegotiation", close + 2)
                }
                _ => ("command", at + 2),
            };
            let node = if parts.len() == 1 && name == "command" {
                parts[0]
            } else {
                unit.node(
                    WireNode::Field,
                    at..end,
                    vec![
                        ("name", FieldValue::Text(name.to_string())),
                        ("value", FieldValue::Unsigned(command.into())),
                    ],
                    &parts,
                )?
            };
            children.push(node);
            at = end;
            text_start = end;
        }
        if text_start < bytes.len() {
            children.extend(tokens(unit, text_start..bytes.len())?);
        }
        let message = unit.node(WireNode::Message, 0..bytes.len(), Vec::new(), &children)?;
        unit.message(message);
        Ok(Handoff::none())
    }
}
