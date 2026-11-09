use super::stun_attribute::attribute;
use crate::internet::bits;
use crate::wire::{bytes, each_message, number, packed};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, Transport, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// STUN (RFC 8489, and RFC 3489's classic form without the magic cookie)
/// and TURN (RFC 8656), which is STUN's methods for relaying, and its
/// ChannelData messages.
///
/// A message is its type — the method and class its bits interleave — its
/// length, the magic cookie and transaction id, then attributes, each an
/// option: addresses (XOR-mapped ones unmasked), user names, realms,
/// nonces and software as text, error codes, lifetimes, channel numbers,
/// requested transports, ICE's priority and tie-breakers, and the
/// fingerprint. Whether every fingerprint in the unit is right is its
/// `fingerprint_valid`. A message's name joins the method
/// and class (`binding_request`), and its language is TURN's for TURN's
/// methods. A ChannelData message is a channel number, a length and the
/// data it relays. Over TCP messages follow one another.
pub struct Stun {
    turn: bool,
}

impl Stun {
    /// STUN and TURN.
    pub fn all() -> [Self; 2] {
        [false, true].map(|turn| Self { turn })
    }
}

impl Dissector for Stun {
    fn protocol(&self) -> GrammarName {
        if self.turn { "turn" } else { "stun" }
            .parse()
            .expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut fingerprints = None;
        if unit.transport() == Some(Transport::Tcp) {
            let handoff = each_message(unit, 0, |unit, at| message(unit, at, &mut fingerprints))?;
            if let Some(valid) = fingerprints {
                unit.attribute("fingerprint_valid", valid);
            }
            return Ok(handoff);
        }
        let (node, end) = message(unit, 0, &mut fingerprints)?;
        unit.message(node);
        if let Some(valid) = fingerprints {
            unit.attribute("fingerprint_valid", valid);
        }
        if end < unit.len() {
            let rest = end..unit.len();
            unit.trailer(
                "extra",
                rest.clone(),
                crate::address::hex(unit.slice(rest)?),
            )?;
        }
        Ok(Handoff::none())
    }
}

/// The magic cookie (RFC 8489 §6).
pub(super) const COOKIE: u32 = 0x2112_A442;

fn message(
    unit: &mut UnitWriter<'_>,
    at: usize,
    fingerprints: &mut Option<bool>,
) -> Result<(NodeId, usize), NetError> {
    let kind = unit.u16(at)?;
    if kind >> 14 == 1 {
        return channel_data(unit, at);
    }
    if kind >> 14 != 0 {
        return Err(NetError::Malformed(format!(
            "no STUN message begins {kind:#06x}"
        )));
    }
    let length = usize::from(unit.u16(at + 2)?);
    if !length.is_multiple_of(4) {
        return Err(NetError::Malformed(format!("a STUN length of {length}")));
    }
    let method = (kind & 0x000F) | ((kind & 0x00E0) >> 1) | ((kind & 0x3E00) >> 2);
    let class = ((kind & 0x0010) >> 4) | ((kind & 0x0100) >> 7);
    let modern = unit.u32(at + 4)? == COOKIE;
    let word = at..at + 2;
    // The method's twelve bits and the class's two are interleaved.
    let subfields = [
        unit.make_bit_field("method_high", word.clone(), bits(2, 5), kind >> 9 & 0x1F)?,
        unit.make_bit_field("class_high", word.clone(), bits(7, 1), kind >> 8 & 1)?,
        unit.make_bit_field("method_middle", word.clone(), bits(8, 3), kind >> 5 & 7)?,
        unit.make_bit_field("class_low", word.clone(), bits(11, 1), kind >> 4 & 1)?,
        unit.make_bit_field("method_low", word.clone(), bits(12, 4), kind & 0x0F)?,
    ];
    let mut children = vec![packed(unit, "message_type", word, kind.into(), &subfields)?];
    children.push(number(unit, "message_length", at + 2, 2)?.0);
    if modern {
        children.push(number(unit, "magic_cookie", at + 4, 4)?.0);
        children.push(bytes(unit, "transaction_id", at + 8..at + 20)?);
    } else {
        children.push(bytes(unit, "transaction_id", at + 4..at + 20)?);
    }
    let start = at + 20;
    let end = start + length;
    let method_name = match method {
        0x001 => "binding",
        0x002 => "shared_secret",
        0x003 => "allocate",
        0x004 => "refresh",
        0x006 => "send",
        0x007 => "data",
        0x008 => "create_permission",
        0x009 => "channel_bind",
        0x00A => "connect",
        0x00B => "connection_bind",
        0x00C => "connection_attempt",
        _ => "method",
    };
    let class_name = [
        "request",
        "indication",
        "success_response",
        "error_response",
    ][usize::from(class)];
    let name = format!("{method_name}_{class_name}");
    let language = if (3..=0x00C).contains(&method) {
        "turn"
    } else {
        "stun"
    };
    if end > unit.len() {
        if start < unit.len() {
            children.push(unit.make_payload(start..unit.len(), PayloadReason::Fragment, None)?);
        }
        let len = unit.len();
        return Ok((node(unit, &name, language, at..len, &children)?, len));
    }
    let mut cursor = start;
    while cursor < end {
        let (option, next) = attribute(unit, at, cursor, end, modern, fingerprints)?;
        children.push(option);
        cursor = next;
    }
    Ok((node(unit, &name, language, at..end, &children)?, end))
}

/// A ChannelData message (RFC 8656 §12.4).
fn channel_data(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let length = usize::from(unit.u16(at + 2)?);
    let mut children = vec![
        number(unit, "channel_number", at, 2)?.0,
        number(unit, "length", at + 2, 2)?.0,
    ];
    let start = at + 4;
    let end = start + length;
    let stop = end.min(unit.len());
    if start < stop {
        let reason = if end > unit.len() {
            PayloadReason::Fragment
        } else {
            PayloadReason::Data
        };
        children.push(unit.make_payload(start..stop, reason, None)?);
    }
    // Over TCP, ChannelData pads to a multiple of four.
    let mut finish = stop;
    if unit.transport() == Some(Transport::Tcp) && end <= unit.len() {
        let padded = (start + length.next_multiple_of(4)).min(unit.len());
        if padded > end {
            children.push(bytes(unit, "padding", end..padded)?);
            finish = padded;
        }
    }
    Ok((
        node(unit, "channel_data", "turn", at..finish, &children)?,
        finish,
    ))
}

fn node(
    unit: &mut UnitWriter<'_>,
    name: &str,
    language: &str,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    unit.node(
        WireNode::Message,
        range,
        vec![
            ("name", FieldValue::Text(name.into())),
            ("language", FieldValue::Text(format!("code:{language}"))),
        ],
        children,
    )
}
