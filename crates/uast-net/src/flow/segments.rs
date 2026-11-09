//! Finding TCP segments in a capture's tree.

use super::{FlowKey, TcpSegment};
use crate::PortNumber;
use std::net::IpAddr;
use uast_core::{AttributeValue, NodeId, Tree, WireNode};

/// Every TCP segment the capture's packets hold, in capture order, with the
/// addresses of the innermost IP packet that carries it.
pub(crate) fn tcp_segments(capture: &Tree) -> Vec<TcpSegment> {
    let packets = capture
        .pre_order_ids()
        .into_iter()
        .filter(|&id| kind(capture, id) == Some(WireNode::Packet));
    let mut segments = Vec::new();
    for (packet, id) in packets.enumerate() {
        let mut addresses = None;
        for unit in capture.subtree_ids(id) {
            if kind(capture, unit) != Some(WireNode::Unit) {
                continue;
            }
            match language(capture, unit) {
                Some("code:ipv4" | "code:ipv6") => {
                    let source = address(capture, unit, "source");
                    let destination = address(capture, unit, "destination");
                    addresses = source.zip(destination);
                }
                Some("code:tcp") => {
                    if let Some((source, destination)) = addresses
                        && let Some(segment) = segment(capture, unit, packet, source, destination)
                    {
                        segments.push(segment);
                    }
                }
                _ => {}
            }
        }
    }
    segments
}

fn segment(
    tree: &Tree,
    unit: NodeId,
    packet: usize,
    source: IpAddr,
    destination: IpAddr,
) -> Option<TcpSegment> {
    let number = |name: &str| match field(tree, unit, name)? {
        AttributeValue::Integer(value) => Some(*value),
        _ => None,
    };
    let span = tree.node(unit).span;
    let start = span.start as usize + number("data_offset")? as usize * 4;
    let end = span.end as usize;
    Some(TcpSegment {
        key: FlowKey {
            source,
            source_port: PortNumber(u16::try_from(number("source_port")?).ok()?),
            destination,
            destination_port: PortNumber(u16::try_from(number("destination_port")?).ok()?),
        },
        packet,
        sequence: u32::try_from(number("sequence")?).ok()?,
        syn: number("syn")? == 1,
        fin: number("fin")? == 1,
        reset: number("rst")? == 1,
        data: start.min(end)..end,
    })
}

fn kind(tree: &Tree, id: NodeId) -> Option<WireNode> {
    WireNode::from_type(tree.node(id).node_type)
}

fn language(tree: &Tree, id: NodeId) -> Option<&str> {
    tree.node(id)
        .attribute("language")
        .and_then(AttributeValue::as_text)
}

fn address(tree: &Tree, unit: NodeId, name: &str) -> Option<IpAddr> {
    field(tree, unit, name)?.as_text()?.parse().ok()
}

/// A field of `unit` by name, not looking into the units it carries.
fn field<'t>(tree: &'t Tree, unit: NodeId, name: &str) -> Option<&'t AttributeValue> {
    let mut stack = vec![unit];
    while let Some(id) = stack.pop() {
        let node = tree.node(id);
        if kind(tree, id) == Some(WireNode::Field)
            && node.attribute("name").and_then(AttributeValue::as_text) == Some(name)
        {
            return node.attribute("value");
        }
        for &child in node.children.iter().rev() {
            if id == unit || kind(tree, child) != Some(WireNode::Unit) {
                stack.push(child);
            }
        }
    }
    None
}
