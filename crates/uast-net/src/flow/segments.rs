//! Finding TCP segments in a capture's tree.

use super::{FlowKey, TcpSegment};
use crate::internet::{Ipv4, Ipv6};
use crate::ip_field::IpField;
use crate::tcp_field::TcpField;
use crate::transport::Tcp;
use crate::{Dissector, PortNumber};
use std::net::IpAddr;
use uast_core::{AttributeKey, AttributeValue, Grammar, GrammarName, NodeId, Tree, WireNode};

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
            let Some(grammar) = grammar(capture, unit) else {
                continue;
            };
            if grammar == Ipv4.protocol() || grammar == Ipv6.protocol() {
                let source = address(capture, unit, IpField::Source);
                let destination = address(capture, unit, IpField::Destination);
                addresses = source.zip(destination);
            } else if grammar == Tcp.protocol()
                && let Some((source, destination)) = addresses
                && let Some(segment) = segment(capture, unit, packet, source, destination)
            {
                segments.push(segment);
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
    let number = |name: TcpField| match field(tree, unit, name.name())? {
        AttributeValue::Integer(value) => Some(*value),
        _ => None,
    };
    let span = tree.node(unit).span;
    let start = span.start as usize + number(TcpField::DataOffset)? as usize * 4;
    let end = span.end as usize;
    Some(TcpSegment {
        key: FlowKey {
            source,
            source_port: PortNumber(u16::try_from(number(TcpField::SourcePort)?).ok()?),
            destination,
            destination_port: PortNumber(u16::try_from(number(TcpField::DestinationPort)?).ok()?),
        },
        packet,
        sequence: u32::try_from(number(TcpField::Sequence)?).ok()?,
        syn: number(TcpField::Syn)? == 1,
        fin: number(TcpField::Fin)? == 1,
        reset: number(TcpField::Rst)? == 1,
        data: start.min(end)..end,
    })
}

fn kind(tree: &Tree, id: NodeId) -> Option<WireNode> {
    WireNode::from_type(tree.node(id).node_type)
}

/// The grammar a dissected unit was written under: the `language` attribute
/// is `code:` and the grammar, parsed here once.
fn grammar(tree: &Tree, id: NodeId) -> Option<GrammarName> {
    let language = tree
        .node(id)
        .attribute(AttributeKey::Language)
        .and_then(AttributeValue::as_text)?;
    language
        .strip_prefix("code:")?
        .parse::<Grammar>()
        .ok()
        .map(|grammar| grammar.name)
}

fn address(tree: &Tree, unit: NodeId, field_name: IpField) -> Option<IpAddr> {
    field(tree, unit, field_name.name())?
        .as_text()?
        .parse()
        .ok()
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
