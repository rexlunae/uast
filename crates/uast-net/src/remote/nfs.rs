//! NFS versions 2 (RFC 1094), 3 (RFC 1813) and 4 (RFC 7530, 8881) as the
//! procedures ONC RPC calls carry: each a message in NFS's language named
//! for its procedure. The arguments are read as far as the procedure's
//! leading file handle, names, offsets and counts, and version 4's
//! COMPOUND as its tag, minor version and operations, as far as operations
//! this reader knows; the rest stays bytes. A reply's status is read and
//! its results kept as bytes, since a reply does not say which procedure
//! it answers.

use super::xdr::{opaque, uint};
use crate::wire::{bytes, group, number, or_bytes};
use crate::{FieldValue, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{NodeId, WireNode};

/// The procedure `procedure` of NFS `version` with its arguments.
pub(super) fn call(
    unit: &mut UnitWriter<'_>,
    version: u32,
    procedure: u32,
    range: Range<usize>,
) -> Result<NodeId, NetError> {
    let name = procedure_name(version, procedure).unwrap_or("procedure");
    let children = or_bytes(unit, "arguments", range.clone(), |unit| {
        arguments(unit, version, procedure, range.clone())
    })?;
    message(unit, name, Some(version), range, &children)
}

/// A reply's status and results.
pub(super) fn reply(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<NodeId, NetError> {
    let mut children = Vec::new();
    if range.len() >= 4 {
        children.push(uint(unit, "status", range.start)?.0);
        if range.start + 4 < range.end {
            children.push(bytes(unit, "results", range.start + 4..range.end)?);
        }
    } else if !range.is_empty() {
        children.push(bytes(unit, "results", range.clone())?);
    }
    message(unit, "reply", None, range, &children)
}

fn message(
    unit: &mut UnitWriter<'_>,
    name: &str,
    version: Option<u32>,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    let language = match version {
        Some(version) => format!("code:nfs@{version}"),
        None => "code:nfs".to_string(),
    };
    unit.node(
        WireNode::Message,
        range,
        vec![
            ("name", FieldValue::Text(name.into())),
            ("language", FieldValue::Text(language)),
        ],
        children,
    )
}

fn procedure_name(version: u32, procedure: u32) -> Option<&'static str> {
    let names: &[&str] = match version {
        2 => &[
            "null",
            "getattr",
            "setattr",
            "root",
            "lookup",
            "readlink",
            "read",
            "writecache",
            "write",
            "create",
            "remove",
            "rename",
            "link",
            "symlink",
            "mkdir",
            "rmdir",
            "readdir",
            "statfs",
        ],
        3 => &[
            "null",
            "getattr",
            "setattr",
            "lookup",
            "access",
            "readlink",
            "read",
            "write",
            "create",
            "mkdir",
            "symlink",
            "mknod",
            "remove",
            "rmdir",
            "rename",
            "link",
            "readdir",
            "readdirplus",
            "fsstat",
            "fsinfo",
            "pathconf",
            "commit",
        ],
        4 => &["null", "compound"],
        _ => &[],
    };
    names.get(procedure as usize).copied()
}

/// The arguments as far as they are read; the rest is bytes.
fn arguments(
    unit: &mut UnitWriter<'_>,
    version: u32,
    procedure: u32,
    range: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = Vec::new();
    let mut at = range.start;
    let end = range.end;
    if procedure == 0 {
        return if range.is_empty() {
            Ok(nodes)
        } else {
            Err(NetError::Malformed("arguments to NULL".into()))
        };
    }
    match version {
        2 => {
            nodes.push(bytes(unit, "file_handle", at..at + 32)?);
            at += 32;
            match procedure {
                4 | 9 | 10 | 14 | 15 => {
                    let (name, next) = opaque(unit, "name", at, end, true)?;
                    nodes.push(name);
                    at = next;
                }
                6 => {
                    for name in ["offset", "count", "totalcount"] {
                        nodes.push(uint(unit, name, at)?.0);
                        at += 4;
                    }
                }
                _ => {}
            }
        }
        3 => {
            let (handle, next) = opaque(unit, "object", at, end, false)?;
            nodes.push(handle);
            at = next;
            match procedure {
                3 | 8 | 9 | 10 | 11 | 12 | 13 => {
                    let (name, next) = opaque(unit, "name", at, end, true)?;
                    nodes.push(name);
                    at = next;
                }
                4 => {
                    nodes.push(uint(unit, "access", at)?.0);
                    at += 4;
                }
                6 | 7 | 21 => {
                    nodes.push(number(unit, "offset", at, 8)?.0);
                    nodes.push(uint(unit, "count", at + 8)?.0);
                    at += 12;
                    if procedure == 7 {
                        nodes.push(uint(unit, "stable", at)?.0);
                        let (data, next) = opaque(unit, "data", at + 4, end, false)?;
                        nodes.push(data);
                        at = next;
                    }
                }
                _ => {}
            }
        }
        4 => {
            let (tag, next) = opaque(unit, "tag", at, end, true)?;
            nodes.push(tag);
            nodes.push(uint(unit, "minorversion", next)?.0);
            let (field, count) = uint(unit, "argarray_length", next + 4)?;
            nodes.push(field);
            at = next + 8;
            for _ in 0..count {
                match operation(unit, at, end)? {
                    Some((node, next)) => {
                        nodes.push(node);
                        at = next;
                    }
                    None => break,
                }
            }
        }
        _ => return Err(NetError::Malformed(format!("NFS version {version}"))),
    }
    if at > end {
        return Err(NetError::Malformed("NFS arguments overrun".into()));
    }
    if at < end {
        nodes.push(bytes(unit, "arguments", at..end)?);
    }
    Ok(nodes)
}

/// One COMPOUND operation, when this reader knows its arguments.
fn operation(
    unit: &mut UnitWriter<'_>,
    at: usize,
    end: usize,
) -> Result<Option<(NodeId, usize)>, NetError> {
    let code = unit.u32(at)?;
    let name = match code {
        3 => "access",
        4 => "close",
        9 => "getattr",
        10 => "getfh",
        15 => "lookup",
        16 => "lookupp",
        22 => "putfh",
        23 => "putpubfh",
        24 => "putrootfh",
        25 => "read",
        31 => "restorefh",
        32 => "savefh",
        38 => "write",
        53 => "sequence",
        _ => return Ok(None),
    };
    let mut children = vec![uint(unit, "opcode", at)?.0];
    let mut next = at + 4;
    match code {
        3 => {
            children.push(uint(unit, "access", next)?.0);
            next += 4;
        }
        4 => {
            children.push(uint(unit, "seqid", next)?.0);
            children.push(bytes(unit, "stateid", next + 4..next + 20)?);
            next += 20;
        }
        9 => {
            let (field, words) = uint(unit, "bitmap_length", next)?;
            children.push(field);
            next += 4;
            for _ in 0..words {
                children.push(uint(unit, "bitmap", next)?.0);
                next += 4;
            }
        }
        15 => {
            let (name, after) = opaque(unit, "objname", next, end, true)?;
            children.push(name);
            next = after;
        }
        22 => {
            let (handle, after) = opaque(unit, "object", next, end, false)?;
            children.push(handle);
            next = after;
        }
        25 | 38 => {
            children.push(bytes(unit, "stateid", next..next + 16)?);
            children.push(number(unit, "offset", next + 16, 8)?.0);
            next += 24;
            if code == 25 {
                children.push(uint(unit, "count", next)?.0);
                next += 4;
            } else {
                children.push(uint(unit, "stable", next)?.0);
                let (data, after) = opaque(unit, "data", next + 4, end, false)?;
                children.push(data);
                next = after;
            }
        }
        53 => {
            children.push(bytes(unit, "sessionid", next..next + 16)?);
            for name in ["sequenceid", "slotid", "highest_slotid", "cachethis"] {
                next += if name == "sequenceid" { 16 } else { 4 };
                children.push(uint(unit, name, next)?.0);
            }
            next += 4;
        }
        _ => {}
    }
    if next > end {
        return Err(NetError::Malformed(format!("NFS {name} overruns")));
    }
    let node = group(unit, name, at..next, &children)?;
    Ok(Some((node, next)))
}
