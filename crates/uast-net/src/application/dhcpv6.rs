use crate::address::{hex, ipv6};
use crate::{Dissector, FieldValue, Handoff, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId};

/// DHCPv6 (RFC 8415): a message type and a transaction id, or for a relay
/// message a hop count and link and peer addresses, then options, each a
/// 16-bit code and length. Identity associations and relay messages hold
/// options of their own, which nest; addresses, the option request list,
/// the elapsed time and DNS servers are read, the rest kept as hex.
pub struct Dhcpv6;

impl Dissector for Dhcpv6 {
    fn protocol(&self) -> GrammarName {
        "dhcpv6".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let relay = matches!(unit.u8(0)?, 12 | 13);
        let (header, start) = header(unit, 0)?;
        for (name, range, value) in header {
            unit.field(name, range, value)?;
        }
        read(unit, start..unit.len(), true, relay.then_some(0))?;
        Ok(Handoff::none())
    }
}

/// A relay nests the message it relays in option 9, which may itself be a
/// relay; RFC 8415 caps a chain at 32 hops, and deeper nesting stays hex.
const MAX_RELAYS: usize = 32;

/// The message type and then the transaction id, or a relay's hop count and
/// addresses, of the message starting at `at`, and where its options begin.
fn header(unit: &UnitWriter<'_>, at: usize) -> Result<(Vec<Field>, usize), NetError> {
    let kind = unit.u8(at)?;
    if kind == 0 || kind > 36 {
        return Err(NetError::Malformed(format!("DHCPv6 message type {kind}")));
    }
    let mut fields: Vec<Field> = vec![("message_type", at..at + 1, kind.into())];
    let start = if matches!(kind, 12 | 13) {
        let link = ipv6(unit.slice(at + 2..at + 18)?).expect("16 bytes");
        let peer = ipv6(unit.slice(at + 18..at + 34)?).expect("16 bytes");
        fields.push(("hop_count", at + 1..at + 2, unit.u8(at + 1)?.into()));
        fields.push(("link_address", at + 2..at + 18, link.into()));
        fields.push(("peer_address", at + 18..at + 34, peer.into()));
        at + 34
    } else {
        let id = unit.slice(at + 1..at + 4)?;
        let id = u32::from(id[0]) << 16 | u32::from(id[1]) << 8 | u32::from(id[2]);
        fields.push(("transaction_id", at + 1..at + 4, id.into()));
        at + 4
    };
    Ok((fields, start))
}

/// A field read before it is known where it goes: its name, bytes and value.
type Field = (&'static str, Range<usize>, FieldValue);

/// The message relayed in option 9 over `data`: its header fields and its
/// options, or an error when the bytes are not a whole message.
fn relayed(
    unit: &mut UnitWriter<'_>,
    data: Range<usize>,
    depth: usize,
) -> Result<Vec<NodeId>, NetError> {
    // The outermost relay is the first and holds this message at depth 0, so
    // this message, if a relay, is relay `depth + 2`. Only relays count: the
    // client's message inside the last allowed relay is still read.
    let relay = matches!(unit.u8(data.start)?, 12 | 13);
    if relay && depth + 2 > MAX_RELAYS {
        return Err(NetError::Malformed("DHCPv6 relays nest too deeply".into()));
    }
    let (header, start) = header(unit, data.start)?;
    if start > data.end {
        return Err(NetError::Malformed(
            "DHCPv6 relayed message is shorter than its header".into(),
        ));
    }
    let mut fields = Vec::new();
    for (name, range, value) in header {
        fields.push(unit.make_field(name, range, value)?);
    }
    fields.extend(read(
        unit,
        start..data.end,
        false,
        relay.then_some(depth + 1),
    )?);
    Ok(fields)
}

/// The options over `range`: at the top level the unit's options, and
/// inside another option returned to become its children.
///
/// `relays` is how deep the relay holding these options is, when they are a
/// relay's own options: only there is option 9 a message, so nesting only
/// goes on through relays, which [`MAX_RELAYS`] bounds.
fn read(
    unit: &mut UnitWriter<'_>,
    range: Range<usize>,
    top: bool,
    relays: Option<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let code = unit.u16(at)?;
        let length = usize::from(unit.u16(at + 2)?);
        let data = at + 4..at + 4 + length;
        if data.end > range.end {
            return Err(NetError::Malformed(format!(
                "DHCPv6 option {code} at {at} runs past its container"
            )));
        }
        let mut fields = vec![
            unit.make_field("code", at..at + 2, code)?,
            unit.make_field("length", at + 2..at + 4, length as u64)?,
        ];
        let bytes = unit.slice(data.clone())?;
        let d = data.start;
        match (code, length) {
            (_, 0) => {}
            // IA_NA: an IAID, T1 and T2, then options.
            (3, len) if len >= 12 => {
                fields.push(unit.make_field("iaid", d..d + 4, unit.u32(d)?)?);
                fields.push(unit.make_field("t1", d + 4..d + 8, unit.u32(d + 4)?)?);
                fields.push(unit.make_field("t2", d + 8..d + 12, unit.u32(d + 8)?)?);
                fields.extend(read(unit, d + 12..data.end, false, None)?);
            }
            // IA address: an address, two lifetimes, then options.
            (5, len) if len >= 24 => {
                let address = ipv6(unit.slice(d..d + 16)?).expect("16 bytes");
                fields.push(unit.make_field("address", d..d + 16, address)?);
                fields.push(unit.make_field(
                    "preferred_lifetime",
                    d + 16..d + 20,
                    unit.u32(d + 16)?,
                )?);
                fields.push(unit.make_field(
                    "valid_lifetime",
                    d + 20..d + 24,
                    unit.u32(d + 20)?,
                )?);
                fields.extend(read(unit, d + 24..data.end, false, None)?);
            }
            // Option request list.
            (6, len) if len % 2 == 0 => {
                for start in (d..data.end).step_by(2) {
                    fields.push(unit.make_field(
                        "requested",
                        start..start + 2,
                        unit.u16(start)?,
                    )?);
                }
            }
            // Relay message: in a relay, the whole message relayed, read as
            // one when it is one and kept as hex when it is not.
            (9, _) if relays.is_some() => {
                let depth = relays.expect("guarded");
                let mark = unit.mark();
                match relayed(unit, data.clone(), depth) {
                    Ok(nodes) => fields.extend(nodes),
                    Err(_) => {
                        unit.rollback(mark);
                        fields.push(unit.make_field("data", data.clone(), hex(bytes))?);
                    }
                }
            }
            // Elapsed time, in hundredths of a second.
            (8, 2) => fields.push(unit.make_field("elapsed", data.clone(), unit.u16(d)?)?),
            // DNS recursive name servers.
            (23, len) if len % 16 == 0 => {
                for start in (d..data.end).step_by(16) {
                    let address = ipv6(unit.slice(start..start + 16)?).expect("16 bytes");
                    fields.push(unit.make_field("address", start..start + 16, address)?);
                }
            }
            _ => fields.push(unit.make_field("data", data.clone(), hex(bytes))?),
        }
        let node = if top {
            unit.option(code, at..data.end, &fields)?
        } else {
            unit.make_option(code, at..data.end, &fields)?
        };
        nodes.push(node);
        at = data.end;
    }
    Ok(nodes)
}
