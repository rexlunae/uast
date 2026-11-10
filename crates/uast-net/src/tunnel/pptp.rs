use super::{message, padded_text};
use crate::wire::{bytes, each_message, number};
use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::{GrammarName, NodeId};

/// PPTP's control connection (RFC 2637) over TCP: each message a length,
/// a message type, the magic cookie 0x1A2B3C4D and a control message type,
/// then the body that type lays out — the connection's start, stop and
/// echo, and calls' requests, replies, clearing and link settings, read
/// field by field. Fixed 64-byte names and numbers are text up to their
/// NUL padding; call statistics stay bytes. The calls' PPP rides in
/// enhanced GRE.
pub struct Pptp;

impl Dissector for Pptp {
    fn protocol(&self) -> GrammarName {
        "pptp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        each_message(unit, 0, control)
    }
}

const COOKIE: u32 = 0x1A2B_3C4D;

fn control(unit: &mut UnitWriter<'_>, at: usize) -> Result<(NodeId, usize), NetError> {
    let length = usize::from(unit.u16(at)?);
    if unit.u32(at + 4)? != COOKIE || length < 12 {
        return Err(NetError::Malformed(format!(
            "a PPTP message of {length} bytes without its magic cookie"
        )));
    }
    let end = at + length;
    unit.slice(at..end)?;
    let kind = unit.u16(at + 8)?;
    let mut children = vec![
        number(unit, "length", at, 2)?.0,
        number(unit, "message_type", at + 2, 2)?.0,
        number(unit, "magic_cookie", at + 4, 4)?.0,
        number(unit, "control_message_type", at + 8, 2)?.0,
        number(unit, "reserved0", at + 10, 2)?.0,
    ];
    let mut next = at + 12;
    for &(name, width) in body(kind) {
        if next + width > end {
            return Err(NetError::Malformed(format!(
                "a PPTP {} too short for its {name}",
                message_name(kind).unwrap_or("message")
            )));
        }
        children.push(match width {
            64 => padded_text(unit, name, next..next + width)?,
            1 | 2 | 4 => number(unit, name, next, width)?.0,
            _ => bytes(unit, name, next..next + width)?,
        });
        next += width;
    }
    if next < end {
        children.push(bytes(unit, "data", next..end)?);
    }
    let name = message_name(kind).unwrap_or("control_message");
    Ok((message(unit, name, "code:pptp", at..end, &children)?, end))
}

/// The fields of control message type `kind`'s body, with their widths.
fn body(kind: u16) -> &'static [(&'static str, usize)] {
    const CONNECTION: [(&str, usize); 6] = [
        ("framing_capabilities", 4),
        ("bearer_capabilities", 4),
        ("maximum_channels", 2),
        ("firmware_revision", 2),
        ("host_name", 64),
        ("vendor_string", 64),
    ];
    match kind {
        1 => &[
            ("protocol_version", 2),
            ("reserved1", 2),
            CONNECTION[0],
            CONNECTION[1],
            CONNECTION[2],
            CONNECTION[3],
            CONNECTION[4],
            CONNECTION[5],
        ],
        2 => &[
            ("protocol_version", 2),
            ("result_code", 1),
            ("error_code", 1),
            CONNECTION[0],
            CONNECTION[1],
            CONNECTION[2],
            CONNECTION[3],
            CONNECTION[4],
            CONNECTION[5],
        ],
        3 => &[("reason", 1), ("reserved1", 1), ("reserved2", 2)],
        4 => &[("result_code", 1), ("error_code", 1), ("reserved1", 2)],
        5 => &[("identifier", 4)],
        6 => &[
            ("identifier", 4),
            ("result_code", 1),
            ("error_code", 1),
            ("reserved1", 2),
        ],
        7 => &[
            ("call_id", 2),
            ("call_serial_number", 2),
            ("minimum_bps", 4),
            ("maximum_bps", 4),
            ("bearer_type", 4),
            ("framing_type", 4),
            ("packet_receive_window_size", 2),
            ("packet_processing_delay", 2),
            ("phone_number_length", 2),
            ("reserved1", 2),
            ("phone_number", 64),
            ("subaddress", 64),
        ],
        8 => &[
            ("call_id", 2),
            ("peer_call_id", 2),
            ("result_code", 1),
            ("error_code", 1),
            ("cause_code", 2),
            ("connect_speed", 4),
            ("packet_receive_window_size", 2),
            ("packet_processing_delay", 2),
            ("physical_channel_id", 4),
        ],
        9 => &[
            ("call_id", 2),
            ("call_serial_number", 2),
            ("call_bearer_type", 4),
            ("physical_channel_id", 4),
            ("dialed_number_length", 2),
            ("dialing_number_length", 2),
            ("dialed_number", 64),
            ("dialing_number", 64),
            ("subaddress", 64),
        ],
        10 => &[
            ("call_id", 2),
            ("peer_call_id", 2),
            ("result_code", 1),
            ("error_code", 1),
            ("packet_receive_window_size", 2),
            ("packet_transmit_delay", 2),
            ("reserved1", 2),
        ],
        11 => &[
            ("peer_call_id", 2),
            ("reserved1", 2),
            ("connect_speed", 4),
            ("packet_receive_window_size", 2),
            ("packet_transmit_delay", 2),
            ("framing_type", 4),
        ],
        12 => &[("call_id", 2), ("reserved1", 2)],
        13 => &[
            ("call_id", 2),
            ("result_code", 1),
            ("error_code", 1),
            ("cause_code", 2),
            ("reserved1", 2),
            ("call_statistics", 128),
        ],
        14 => &[
            ("peer_call_id", 2),
            ("reserved1", 2),
            ("crc_errors", 4),
            ("framing_errors", 4),
            ("hardware_overruns", 4),
            ("buffer_overruns", 4),
            ("timeout_errors", 4),
            ("alignment_errors", 4),
        ],
        15 => &[
            ("peer_call_id", 2),
            ("reserved1", 2),
            ("send_accm", 4),
            ("receive_accm", 4),
        ],
        _ => &[],
    }
}

/// The name of control message type `kind`.
fn message_name(kind: u16) -> Option<&'static str> {
    Some(match kind {
        1 => "start_control_connection_request",
        2 => "start_control_connection_reply",
        3 => "stop_control_connection_request",
        4 => "stop_control_connection_reply",
        5 => "echo_request",
        6 => "echo_reply",
        7 => "outgoing_call_request",
        8 => "outgoing_call_reply",
        9 => "incoming_call_request",
        10 => "incoming_call_reply",
        11 => "incoming_call_connected",
        12 => "call_clear_request",
        13 => "call_disconnect_notify",
        14 => "wan_error_notify",
        15 => "set_link_info",
        _ => return None,
    })
}
