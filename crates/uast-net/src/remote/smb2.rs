//! SMB versions 2 and 3 (MS-SMB2): a 64-byte header, then the command's
//! structure. A compound request or response chains messages by the
//! offset to the next. NEGOTIATE requests and responses, TREE_CONNECT's
//! path and CREATE's file name are read field by field; other bodies stay
//! bytes. SMB 3's encrypted messages are a transform header and the
//! encrypted message; its compressed ones a header and the compressed
//! bytes.

use super::smb::{guid, le, message, rest, utf16};
use crate::internet::bits;
use crate::wire::{bytes, or_bytes, packed};
use crate::{NetError, PayloadReason, UnitWriter};
use std::ops::Range;
use uast_core::NodeId;

const COMMANDS: [&str; 19] = [
    "negotiate",
    "session_setup",
    "logoff",
    "tree_connect",
    "tree_disconnect",
    "create",
    "close",
    "flush",
    "read",
    "write",
    "lock",
    "ioctl",
    "cancel",
    "echo",
    "query_directory",
    "change_notify",
    "query_info",
    "set_info",
    "oplock_break",
];

/// The messages, one or a compound chain, filling `range`.
pub(super) fn read(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let next = unit.u32(at + 20)? as usize;
        let end = if next == 0 { range.end } else { at + next };
        if end > range.end || end < at + 64 {
            return Err(NetError::Malformed(format!(
                "an SMB2 message at {at} ends at {end}"
            )));
        }
        nodes.push(one(unit, at..end)?);
        at = end;
    }
    Ok(nodes)
}

fn one(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<NodeId, NetError> {
    let at = range.start;
    if unit.u16(at + 4)? != 64 {
        return Err(NetError::Malformed("an SMB2 header's size".into()));
    }
    let command = unit.u16(at + 12)?;
    let flags = unit.u32(at + 16)?;
    let word = at + 16..at + 20;
    let subfields = [
        unit.make_bit_field(
            "replay_operation",
            word.clone(),
            bits(2, 1),
            flags >> 29 & 1,
        )?,
        unit.make_bit_field("dfs_operations", word.clone(), bits(3, 1), flags >> 28 & 1)?,
        unit.make_bit_field("priority", word.clone(), bits(25, 3), flags >> 4 & 7)?,
        unit.make_bit_field("signed", word.clone(), bits(28, 1), flags >> 3 & 1)?,
        unit.make_bit_field(
            "related_operations",
            word.clone(),
            bits(29, 1),
            flags >> 2 & 1,
        )?,
        unit.make_bit_field("async_command", word.clone(), bits(30, 1), flags >> 1 & 1)?,
        unit.make_bit_field("server_to_redir", word.clone(), bits(31, 1), flags & 1)?,
    ];
    let mut children = vec![
        bytes(unit, "protocol_id", at..at + 4)?,
        le(unit, "structure_size", at + 4, 2)?.0,
        le(unit, "credit_charge", at + 6, 2)?.0,
        le(unit, "status", at + 8, 4)?.0,
        le(unit, "command", at + 12, 2)?.0,
        le(unit, "credits", at + 14, 2)?.0,
        packed(unit, "flags", word, flags.into(), &subfields)?,
        le(unit, "next_command", at + 20, 4)?.0,
        le(unit, "message_id", at + 24, 8)?.0,
    ];
    if flags & 2 != 0 {
        children.push(le(unit, "async_id", at + 32, 8)?.0);
    } else {
        children.push(le(unit, "reserved", at + 32, 4)?.0);
        children.push(le(unit, "tree_id", at + 36, 4)?.0);
    }
    children.push(le(unit, "session_id", at + 40, 8)?.0);
    children.push(bytes(unit, "signature", at + 48..at + 64)?);
    let response = flags & 1 != 0;
    let body = at + 64..range.end;
    children.extend(or_bytes(unit, "body", body.clone(), |unit| {
        structure(unit, command, response, at, body)
    })?);
    let name = COMMANDS
        .get(usize::from(command))
        .copied()
        .unwrap_or("command");
    message(unit, name, Some(2), range, &children)
}

/// A command's structure; `header` is where its message begins, which
/// offsets count from.
fn structure(
    unit: &mut UnitWriter<'_>,
    command: u16,
    response: bool,
    header: usize,
    body: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let at = body.start;
    let mut nodes = vec![le(unit, "structure_size", at, 2)?.0];
    let mut next = at + 2;
    match (command, response) {
        (0, false) => {
            let (field, dialects) = le(unit, "dialect_count", at + 2, 2)?;
            nodes.push(field);
            nodes.push(le(unit, "security_mode", at + 4, 2)?.0);
            nodes.push(le(unit, "reserved", at + 6, 2)?.0);
            nodes.push(le(unit, "capabilities", at + 8, 4)?.0);
            nodes.push(guid(unit, "client_guid", at + 12)?);
            nodes.push(le(unit, "negotiate_context_offset", at + 28, 4)?.0);
            nodes.push(le(unit, "negotiate_context_count", at + 32, 2)?.0);
            nodes.push(le(unit, "reserved2", at + 34, 2)?.0);
            next = at + 36;
            for _ in 0..dialects {
                nodes.push(le(unit, "dialect", next, 2)?.0);
                next += 2;
            }
        }
        (0, true) => {
            nodes.push(le(unit, "security_mode", at + 2, 2)?.0);
            nodes.push(le(unit, "dialect_revision", at + 4, 2)?.0);
            nodes.push(le(unit, "negotiate_context_count", at + 6, 2)?.0);
            nodes.push(guid(unit, "server_guid", at + 8)?);
            nodes.push(le(unit, "capabilities", at + 24, 4)?.0);
            nodes.push(le(unit, "max_transact_size", at + 28, 4)?.0);
            nodes.push(le(unit, "max_read_size", at + 32, 4)?.0);
            nodes.push(le(unit, "max_write_size", at + 36, 4)?.0);
            nodes.push(le(unit, "system_time", at + 40, 8)?.0);
            nodes.push(le(unit, "server_start_time", at + 48, 8)?.0);
            nodes.push(le(unit, "security_buffer_offset", at + 56, 2)?.0);
            nodes.push(le(unit, "security_buffer_length", at + 58, 2)?.0);
            nodes.push(le(unit, "negotiate_context_offset", at + 60, 4)?.0);
            next = at + 64;
        }
        (3, false) => {
            nodes.push(le(unit, "flags", at + 2, 2)?.0);
            let (field, offset) = le(unit, "path_offset", at + 4, 2)?;
            nodes.push(field);
            let (field, length) = le(unit, "path_length", at + 6, 2)?;
            nodes.push(field);
            next = at + 8;
            let start = header + offset as usize;
            if length > 0 && start == next {
                let end = start + length as usize;
                unit.slice(start..end)?;
                nodes.push(utf16(unit, "path", start..end)?);
                next = end;
            }
        }
        (5, false) => {
            for (name, offset, width) in [
                ("security_flags", 2, 1),
                ("requested_oplock_level", 3, 1),
                ("impersonation_level", 4, 4),
                ("smb_create_flags", 8, 8),
                ("reserved", 16, 8),
                ("desired_access", 24, 4),
                ("file_attributes", 28, 4),
                ("share_access", 32, 4),
                ("create_disposition", 36, 4),
                ("create_options", 40, 4),
                ("name_offset", 44, 2),
                ("name_length", 46, 2),
                ("create_contexts_offset", 48, 4),
                ("create_contexts_length", 52, 4),
            ] {
                nodes.push(le(unit, name, at + offset, width)?.0);
            }
            next = at + 56;
            let start = header + unit.u16(at + 44)? as usize;
            let length = unit.u16(at + 46)? as usize;
            if length > 0 && start == next {
                let end = start + length;
                unit.slice(start..end)?;
                nodes.push(utf16(unit, "name", start..end)?);
                next = end;
            }
        }
        _ => {}
    }
    if next > body.end {
        return Err(NetError::Malformed("an SMB2 structure overruns".into()));
    }
    rest(unit, "buffer", next..body.end, &mut nodes)?;
    Ok(nodes)
}

/// An encrypted message: SMB 3's transform header and what it encrypts.
pub(super) fn transform(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
) -> Result<NodeId, NetError> {
    let at = range.start;
    let mut children = vec![
        bytes(unit, "protocol_id", at..at + 4)?,
        bytes(unit, "signature", at + 4..at + 20)?,
        bytes(unit, "nonce", at + 20..at + 36)?,
        le(unit, "original_message_size", at + 36, 4)?.0,
        le(unit, "reserved", at + 40, 2)?.0,
        le(unit, "flags", at + 42, 2)?.0,
        le(unit, "session_id", at + 44, 8)?.0,
    ];
    if at + 52 < range.end {
        children.push(unit.make_payload(at + 52..range.end, PayloadReason::Encrypted, None)?);
    }
    message(unit, "transform", Some(3), range, &children)
}

/// A compressed message: SMB 3.1.1's compression header and the
/// compressed bytes.
pub(super) fn compressed(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
) -> Result<NodeId, NetError> {
    let at = range.start;
    let mut children = vec![
        bytes(unit, "protocol_id", at..at + 4)?,
        le(unit, "original_compressed_segment_size", at + 4, 4)?.0,
        le(unit, "compression_algorithm", at + 8, 2)?.0,
        le(unit, "flags", at + 10, 2)?.0,
        le(unit, "offset", at + 12, 4)?.0,
    ];
    if at + 16 < range.end {
        children.push(unit.make_payload(at + 16..range.end, PayloadReason::Data, None)?);
    }
    message(unit, "compression_transform", Some(3), range, &children)
}
