//! SMB version 1 (MS-CIFS, MS-SMB): a 32-byte header, then parameter
//! words and data bytes. A NEGOTIATE request's data is the dialects the
//! client offers.

use super::smb::{le, message, rest};
use crate::internet::bits;
use crate::wire::{bytes, group, or_bytes, packed};
use crate::{NetError, UnitWriter};
use std::ops::Range;
use uast_core::NodeId;

/// The message filling `range`.
pub(super) fn read(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<NodeId, NetError> {
    let at = range.start;
    unit.slice(at..at + 32)?;
    let command = unit.u8(at + 4)?;
    let flags = unit.u8(at + 9)?;
    let reply = flags & 0x80 != 0;
    let byte = at + 9..at + 10;
    let subfields = [
        unit.make_bit_field("reply", byte.clone(), bits(0, 1), reply)?,
        unit.make_bit_field(
            "canonicalized_paths",
            byte.clone(),
            bits(3, 1),
            flags & 0x10 != 0,
        )?,
        unit.make_bit_field(
            "case_insensitive",
            byte.clone(),
            bits(4, 1),
            flags & 0x08 != 0,
        )?,
    ];
    let mut children = vec![
        bytes(unit, "protocol", at..at + 4)?,
        le(unit, "command", at + 4, 1)?.0,
        le(unit, "status", at + 5, 4)?.0,
        packed(unit, "flags", byte, flags.into(), &subfields)?,
        le(unit, "flags2", at + 10, 2)?.0,
        le(unit, "pid_high", at + 12, 2)?.0,
        bytes(unit, "security_features", at + 14..at + 22)?,
        le(unit, "reserved", at + 22, 2)?.0,
        le(unit, "tid", at + 24, 2)?.0,
        le(unit, "pid_low", at + 26, 2)?.0,
        le(unit, "uid", at + 28, 2)?.0,
        le(unit, "mid", at + 30, 2)?.0,
    ];
    let body = at + 32..range.end;
    children.extend(or_bytes(unit, "body", body.clone(), |unit| {
        parameters(unit, command, reply, body)
    })?);
    let name = command_name(command).unwrap_or("command");
    message(unit, name, Some(1), range, &children)
}

fn command_name(command: u8) -> Option<&'static str> {
    Some(match command {
        0x04 => "close",
        0x2B => "echo",
        0x2E => "read_andx",
        0x2F => "write_andx",
        0x32 => "transaction2",
        0x71 => "tree_disconnect",
        0x72 => "negotiate",
        0x73 => "session_setup_andx",
        0x74 => "logoff_andx",
        0x75 => "tree_connect_andx",
        0xA2 => "nt_create_andx",
        _ => return None,
    })
}

/// The parameter words and data bytes.
fn parameters(
    unit: &mut UnitWriter<'_>,
    command: u8,
    reply: bool,
    body: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let at = body.start;
    let (field, words) = le(unit, "word_count", at, 1)?;
    let mut nodes = vec![field];
    let words_end = at + 1 + words as usize * 2;
    if words > 0 {
        nodes.push(bytes(unit, "parameter_words", at + 1..words_end)?);
    }
    let (field, count) = le(unit, "byte_count", words_end, 2)?;
    nodes.push(field);
    let start = words_end + 2;
    let end = start + count as usize;
    if end > body.end {
        return Err(NetError::Malformed("SMB data overruns".into()));
    }
    if command == 0x72 && !reply {
        let mut cursor = start;
        while cursor < end {
            let stop = unit
                .slice(cursor + 1..end)?
                .iter()
                .position(|&byte| byte == 0)
                .map(|offset| cursor + 1 + offset + 1)
                .ok_or_else(|| NetError::Malformed("an unterminated SMB dialect".into()))?;
            let text = String::from_utf8_lossy(unit.slice(cursor + 1..stop - 1)?).into_owned();
            let children = [
                le(unit, "buffer_format", cursor, 1)?.0,
                unit.make_field("dialect_string", cursor + 1..stop, text)?,
            ];
            nodes.push(group(unit, "dialect", cursor..stop, &children)?);
            cursor = stop;
        }
    } else {
        rest(unit, "data", start..end, &mut nodes)?;
    }
    rest(unit, "extra", end..body.end, &mut nodes)?;
    Ok(nodes)
}
