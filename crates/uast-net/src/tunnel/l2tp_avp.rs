use crate::internet::bits;
use crate::wire::{bytes, number, text};
use crate::{NetError, UnitWriter};
use uast_core::NodeId;

/// One attribute-value pair at `at`, ending by `limit`, as an option
/// numbered by its attribute type: the mandatory and hidden bits and the
/// length, the vendor, the type and the value. A hidden value is encrypted
/// and stays bytes; IETF values are numbers or text where RFC 2661 and RFC
/// 3931 say so. Returns the option, where it ends, and the message type
/// when this is the Message Type AVP.
pub(super) fn avp(
    unit: &mut UnitWriter<'_>,
    at: usize,
    limit: usize,
) -> Result<(NodeId, usize, Option<u16>), NetError> {
    let word = unit.u16(at)?;
    let length = usize::from(word & 0x03FF);
    let end = at + length;
    if length < 6 || end > limit {
        return Err(NetError::Malformed(format!(
            "an L2TP AVP of {length} bytes at {at}"
        )));
    }
    let head = at..at + 2;
    let subfields = [
        unit.make_bit_field("mandatory", head.clone(), bits(0, 1), word >> 15)?,
        unit.make_bit_field("hidden", head.clone(), bits(1, 1), (word >> 14) & 1)?,
        unit.make_bit_field("reserved", head.clone(), bits(2, 4), (word >> 10) & 0x0F)?,
        unit.make_bit_field("length", head.clone(), bits(6, 10), length as u64)?,
    ];
    let hidden = word & 0x4000 != 0;
    let mut fields = vec![crate::wire::packed(
        unit,
        "avp_header",
        head,
        word.into(),
        &subfields,
    )?];
    let (vendor_field, vendor) = number(unit, "vendor_id", at + 2, 2)?;
    let (type_field, kind) = number(unit, "attribute_type", at + 4, 2)?;
    fields.push(vendor_field);
    fields.push(type_field);
    let value = at + 6..end;
    let ietf = vendor == 0;
    let mut message_type = None;
    if !value.is_empty() {
        let width = value.len();
        fields.push(match kind {
            _ if hidden || !ietf => bytes(unit, "value", value)?,
            7 | 8 | 21 | 22 | 23 | 30 => text(unit, "value", value)?,
            0 | 2 | 3 | 4 | 9 | 10 | 14 | 15 | 16 | 17 | 18 | 19 | 24 | 25 | 38 | 61
                if width <= 4 =>
            {
                let (node, raw) = number(unit, "value", value.start, width)?;
                if kind == 0 && width == 2 {
                    message_type = Some(raw as u16);
                }
                node
            }
            _ => bytes(unit, "value", value)?,
        });
    }
    let option = unit.make_option(kind, at..end, &fields)?;
    Ok((option, end, message_type))
}

/// The name of control message type `kind`.
pub(super) fn message_name(kind: u16) -> Option<&'static str> {
    Some(match kind {
        1 => "start_control_connection_request",
        2 => "start_control_connection_reply",
        3 => "start_control_connection_connected",
        4 => "stop_control_connection_notification",
        6 => "hello",
        7 => "outgoing_call_request",
        8 => "outgoing_call_reply",
        9 => "outgoing_call_connected",
        10 => "incoming_call_request",
        11 => "incoming_call_reply",
        12 => "incoming_call_connected",
        14 => "call_disconnect_notify",
        15 => "wan_error_notify",
        16 => "set_link_info",
        20 => "explicit_acknowledgement",
        _ => return None,
    })
}
