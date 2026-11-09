use super::nfs;
use super::rpc_program::RpcProgram;
use super::xdr::{opaque, uint};
use crate::internet::bits;
use crate::wire::{bytes, each_message, group, or_bytes, packed};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, Transport, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// ONC RPC version 2 (RFC 5531), on its own and as NFS.
///
/// A message is a call — its transaction id, RPC version, program, version
/// and procedure, credential and verifier, then the arguments — or a reply:
/// accepted with a verifier, a status and the results, or denied with why.
/// Over TCP each message follows a record mark, a last-fragment bit and a
/// length; a record that is not the last of its message is a fragment.
/// A call to NFS (program 100003) holds the procedure as a message in
/// NFS's language, read by [`nfs`]; a reply read as NFS (port 2049) holds
/// NFS's status and results the same way. Other programs' arguments and
/// results stay bytes.
pub struct OncRpc {
    program: RpcProgram,
}

impl OncRpc {
    /// RPC itself and NFS.
    pub fn all() -> [Self; 2] {
        [RpcProgram::Rpc, RpcProgram::Nfs].map(|program| Self { program })
    }
}

/// NFS's program number.
const NFS: u32 = 100_003;

impl Dissector for OncRpc {
    fn protocol(&self) -> GrammarName {
        self.program.name().parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        if unit.transport() == Some(Transport::Tcp) {
            let mut continuing = false;
            return each_message(unit, 0, |unit, at| self.record(unit, at, &mut continuing));
        }
        let len = unit.len();
        let (name, children) = self.body(unit, 0..len)?;
        let node = node(unit, name, 0..len, &children)?;
        unit.message(node);
        Ok(Handoff::none())
    }
}

impl OncRpc {
    /// One record fragment over TCP, and where it ends. `continuing` says
    /// whether an earlier fragment left its record unfinished: then this
    /// fragment starts mid-message, and like every fragment of a record
    /// split in several it stays a fragment rather than being read alone.
    fn record(
        &self,
        unit: &mut UnitWriter<'_>,
        at: usize,
        continuing: &mut bool,
    ) -> Result<(NodeId, usize), NetError> {
        let mark = unit.u32(at)?;
        let last = mark >> 31 == 1;
        let continuation = std::mem::replace(continuing, !last);
        let length = (mark & 0x7FFF_FFFF) as usize;
        let range = at..at + 4;
        let subfields = [
            unit.make_bit_field("last_fragment", range.clone(), bits(0, 1), last)?,
            unit.make_bit_field("fragment_length", range.clone(), bits(1, 31), length as u64)?,
        ];
        let mut children = vec![packed(unit, "record_mark", range, mark.into(), &subfields)?];
        let start = at + 4;
        let end = start + length;
        if end > unit.len() || !last || continuation {
            let stop = end.min(unit.len());
            if start < stop {
                children.push(unit.make_payload(start..stop, PayloadReason::Fragment, None)?);
            }
            return Ok((node(unit, "record", at..stop, &children)?, stop));
        }
        let (name, body) = self.body(unit, start..end)?;
        children.extend(body);
        Ok((node(unit, name, at..end, &children)?, end))
    }

    /// A call or a reply filling `range`: its name and nodes.
    fn body(
        &self,
        unit: &mut UnitWriter<'_>,
        range: Range<usize>,
    ) -> Result<(&'static str, Vec<NodeId>), NetError> {
        let at = range.start;
        let mut nodes = vec![uint(unit, "xid", at)?.0];
        let (field, kind) = uint(unit, "msg_type", at + 4)?;
        nodes.push(field);
        match kind {
            0 => {
                let (field, version) = uint(unit, "rpcvers", at + 8)?;
                if version != 2 {
                    return Err(NetError::Malformed(format!("ONC RPC version {version}")));
                }
                nodes.push(field);
                let (field, program) = uint(unit, "prog", at + 12)?;
                nodes.push(field);
                let (field, program_version) = uint(unit, "vers", at + 16)?;
                nodes.push(field);
                let (field, procedure) = uint(unit, "proc", at + 20)?;
                nodes.push(field);
                let (credential, next) = auth(unit, "cred", at + 24, range.end)?;
                nodes.push(credential);
                let (verifier, next) = auth(unit, "verf", next, range.end)?;
                nodes.push(verifier);
                let arguments = next..range.end;
                if program == NFS {
                    nodes.push(nfs::call(unit, program_version, procedure, arguments)?);
                } else if !arguments.is_empty() {
                    nodes.push(bytes(unit, "arguments", arguments)?);
                }
                Ok(("call", nodes))
            }
            1 => {
                let (field, stat) = uint(unit, "reply_stat", at + 8)?;
                nodes.push(field);
                let mut next = at + 12;
                if stat == 0 {
                    let (verifier, after) = auth(unit, "verf", next, range.end)?;
                    nodes.push(verifier);
                    let (field, accept) = uint(unit, "accept_stat", after)?;
                    nodes.push(field);
                    next = after + 4;
                    if accept == 2 {
                        nodes.push(uint(unit, "low", next)?.0);
                        nodes.push(uint(unit, "high", next + 4)?.0);
                        next += 8;
                    }
                    let results = next..range.end;
                    if accept == 0 && self.program == RpcProgram::Nfs {
                        nodes.push(nfs::reply(unit, results)?);
                        next = range.end;
                    }
                } else {
                    let (field, reject) = uint(unit, "reject_stat", next)?;
                    nodes.push(field);
                    next += 4;
                    if reject == 0 {
                        nodes.push(uint(unit, "low", next)?.0);
                        nodes.push(uint(unit, "high", next + 4)?.0);
                        next += 8;
                    } else {
                        nodes.push(uint(unit, "auth_stat", next)?.0);
                        next += 4;
                    }
                }
                if next < range.end {
                    nodes.push(bytes(unit, "results", next..range.end)?);
                }
                Ok(("reply", nodes))
            }
            _ => Err(NetError::Malformed(format!("ONC RPC message type {kind}"))),
        }
    }
}

/// A credential or verifier: its flavor and body.
fn auth(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    limit: usize,
) -> Result<(NodeId, usize), NetError> {
    let (flavor_node, flavor) = uint(unit, "flavor", at)?;
    let size = unit.u32(at + 4)? as usize;
    if flavor == 1 && at + 8 + size <= limit {
        let body = at + 8..at + 8 + size;
        let mut children = vec![flavor_node, uint(unit, "length", at + 4)?.0];
        children.extend(or_bytes(unit, "body", body.clone(), |unit| {
            unix(unit, body.clone())
        })?);
        let end = at + 8 + size.next_multiple_of(4);
        if end > body.end {
            children.push(bytes(unit, "padding", body.end..end)?);
        }
        return Ok((group(unit, name, at..end, &children)?, end));
    }
    let (body, end) = opaque(unit, "body", at + 4, limit, false)?;
    Ok((group(unit, name, at..end, &[flavor_node, body])?, end))
}

/// AUTH_UNIX's (AUTH_SYS's) body: a stamp, the caller's machine name, its
/// user and group, and its other groups.
fn unix(unit: &mut UnitWriter<'_>, body: Range<usize>) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = vec![uint(unit, "stamp", body.start)?.0];
    let (name, mut at) = opaque(unit, "machinename", body.start + 4, body.end, true)?;
    nodes.push(name);
    nodes.push(uint(unit, "uid", at)?.0);
    nodes.push(uint(unit, "gid", at + 4)?.0);
    let (field, count) = uint(unit, "gids_length", at + 8)?;
    nodes.push(field);
    at += 12;
    for _ in 0..count {
        nodes.push(uint(unit, "gid", at)?.0);
        at += 4;
    }
    if at != body.end {
        return Err(NetError::Malformed("an AUTH_UNIX body's length".into()));
    }
    Ok(nodes)
}

fn node(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    unit.node(
        WireNode::Message,
        range,
        vec![
            ("name", FieldValue::Text(name.into())),
            ("language", FieldValue::Text("code:onc-rpc".into())),
        ],
        children,
    )
}
