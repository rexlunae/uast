use super::message;
use crate::{Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::{GrammarName, NodeId};

/// NetBEUI's NetBIOS Frames protocol on LLC (obsolete): a header's
/// length, the 0xEFFF delimiter, a command, two data words and the
/// transmit and response correlators, then for the 44-byte header of a
/// name or datagram frame the destination and source names, and for the
/// 14-byte header of a session frame the destination and source session
/// numbers. Integers are little-endian. Datagrams and session data that
/// begin with an SMB signature are handed on as SMB.
pub struct Netbeui;

impl Dissector for Netbeui {
    fn protocol(&self) -> GrammarName {
        "netbeui".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let length = usize::from(unit.u16(0)?);
        if unit.u16(2)? != 0xEFFF || (length != 44 && length != 14) {
            return Err(NetError::Malformed(format!(
                "a NetBIOS frame header of {length} bytes without its delimiter"
            )));
        }
        unit.slice(0..length)?;
        let command = unit.u8(4)?;
        let mut children: Vec<NodeId> = vec![
            unit.make_field("length", 0..2, length as u64)?,
            unit.make_field("delimiter", 2..4, 0xEFFFu16)?,
            unit.make_field("command", 4..5, command)?,
            unit.make_field("data1", 5..6, unit.u8(5)?)?,
            unit.make_field("data2", 6..8, unit.u16(6)?)?,
            unit.make_field("transmit_correlator", 8..10, unit.u16(8)?)?,
            unit.make_field("response_correlator", 10..12, unit.u16(10)?)?,
        ];
        if length == 44 {
            children.push(name(unit, "destination_name", 12)?);
            children.push(name(unit, "source_name", 28)?);
        } else {
            children.push(unit.make_field("destination_number", 12..13, unit.u8(12)?)?);
            children.push(unit.make_field("source_number", 13..14, unit.u8(13)?)?);
        }
        let label = command_name(command).unwrap_or("frame");
        let msg = message(unit, label, "code:netbeui", 0..length, &children)?;
        unit.message(msg);
        let rest = length..unit.len();
        let smb = unit
            .slice(rest.clone())?
            .get(1..4)
            .is_some_and(|signature| signature == b"SMB");
        Ok(if smb && matches!(command, 0x08 | 0x09 | 0x15 | 0x16) {
            Handoff::to(rest, Demux::Grammar("smb".parse().expect("listed")))
        } else {
            Handoff::opaque(rest, PayloadReason::Data)
        })
    }
}

/// A sixteen-byte NetBIOS name at `at`, its last byte the suffix.
fn name(unit: &mut UnitWriter<'_>, field: &str, at: usize) -> Result<NodeId, NetError> {
    let raw = unit.slice(at..at + 16)?;
    let text = String::from_utf8_lossy(&raw[..15]).trim_end().to_string();
    let value = format!("{text}<{:02x}>", raw[15]);
    unit.make_field(field, at..at + 16, value)
}

/// The name of command `command`.
fn command_name(command: u8) -> Option<&'static str> {
    Some(match command {
        0x00 => "add_group_name_query",
        0x01 => "add_name_query",
        0x02 => "name_in_conflict",
        0x03 => "status_query",
        0x07 => "terminate_trace",
        0x08 => "datagram",
        0x09 => "datagram_broadcast",
        0x0A => "name_query",
        0x0D => "add_name_response",
        0x0E => "name_recognized",
        0x0F => "status_response",
        0x13 => "terminate_trace_local_and_remote",
        0x14 => "data_ack",
        0x15 => "data_first_middle",
        0x16 => "data_only_last",
        0x17 => "session_confirm",
        0x18 => "session_end",
        0x19 => "session_initialize",
        0x1A => "no_receive",
        0x1B => "receive_outstanding",
        0x1C => "receive_continue",
        0x1F => "session_alive",
        _ => return None,
    })
}
