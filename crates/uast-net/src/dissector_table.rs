use crate::unit_parts::UnitParts;
use crate::{Demux, Dissector, Endpoints, NetError, Next, PayloadReason, PortNumber, Transport};
use std::collections::HashMap;
use uast_core::{
    AttributeKey, AttributeValue, ByteOrder, Grammar, GrammarName, NodeId, NodeType, Protocol,
    Span, Tree, TreeBuilder, WireNode,
};

/// The readers this table knows, and the driver that nests their units.
///
/// [`DissectorTable::dissect`] reads one message: the first protocol's unit,
/// then whatever its payload is said to be, and so on until a payload is
/// opaque, unknown, or has no reader. A reader that refuses its bytes does not
/// fail the message: the bytes it was given stay a [`WireNode::Payload`] with
/// `reason: malformed` and the refusal as its `message`, and the units around
/// it stand. Only the outermost unit's refusal is an error.
pub struct DissectorTable {
    readers: HashMap<GrammarName, Box<dyn Dissector>>,
    max_depth: usize,
}

impl Default for DissectorTable {
    fn default() -> Self {
        Self::new()
    }
}

impl DissectorTable {
    /// How deeply units may nest before the table stops following them. Real
    /// stacks are under a dozen deep; a tunnel that claims to hold itself is not.
    pub const MAX_DEPTH: usize = 32;

    /// A table with no readers.
    pub fn new() -> Self {
        Self {
            readers: HashMap::new(),
            max_depth: Self::MAX_DEPTH,
        }
    }

    /// A table with every reader this crate has.
    pub fn standard() -> Self {
        let mut table = Self::new();
        crate::link::register(&mut table);
        crate::internet::register(&mut table);
        crate::transport::register(&mut table);
        crate::text::register(&mut table);
        crate::application::register(&mut table);
        crate::asn1::register(&mut table);
        crate::secure::register(&mut table);
        crate::multiplexed::register(&mut table);
        crate::routing::register(&mut table);
        crate::remote::register(&mut table);
        crate::messaging::register(&mut table);
        crate::industrial::register(&mut table);
        crate::media::register(&mut table);
        crate::tunnel::register(&mut table);
        crate::legacy::register(&mut table);
        table
    }

    /// Adds a reader, replacing any for the same protocol.
    pub fn register(&mut self, dissector: impl Dissector + 'static) {
        self.readers
            .insert(dissector.protocol(), Box::new(dissector));
    }

    /// The table with a reader added.
    pub fn with(mut self, dissector: impl Dissector + 'static) -> Self {
        self.register(dissector);
        self
    }

    /// Whether a reader is registered for a protocol.
    pub fn reads(&self, protocol: GrammarName) -> bool {
        self.readers.contains_key(&protocol)
    }

    /// One message, read as `protocol`, as a tree whose spans are offsets into `bytes`.
    pub fn dissect(&self, protocol: &Grammar, bytes: &[u8]) -> Result<Tree, NetError> {
        self.dissect_carried(protocol, None, bytes)
    }

    /// [`DissectorTable::dissect`] for a message lifted out of `transport`,
    /// for protocols framed differently on each: DNS over TCP begins with a
    /// length, and over UDP does not.
    pub fn dissect_over(
        &self,
        protocol: &Grammar,
        transport: Transport,
        bytes: &[u8],
    ) -> Result<Tree, NetError> {
        self.dissect_carried(protocol, Some(transport), bytes)
    }

    fn dissect_carried(
        &self,
        protocol: &Grammar,
        transport: Option<Transport>,
        bytes: &[u8],
    ) -> Result<Tree, NetError> {
        let mut builder = TreeBuilder::new();
        let order = fixed_order(protocol).unwrap_or(ByteOrder::Big);
        let body = self.unit_between(
            &mut builder,
            protocol,
            bytes,
            0,
            order,
            order,
            0,
            None,
            transport,
            None,
        )?;
        let root = builder.push(
            NodeType::ROOT,
            span(0, bytes.len()),
            vec![language(protocol)],
            &[body],
        )?;
        Ok(builder.finish(root)?)
    }

    /// Reads one unit of `protocol` from `bytes`, which start `base` bytes into
    /// the message, inheriting `order` when the protocol fixes none.
    ///
    /// This is what a capture reader calls per packet; [`DissectorTable::dissect`]
    /// calls it for a lone message.
    pub fn unit(
        &self,
        builder: &mut TreeBuilder,
        protocol: &Grammar,
        bytes: &[u8],
        base: u64,
        order: ByteOrder,
        depth: usize,
    ) -> Result<NodeId, NetError> {
        self.unit_between(
            builder, protocol, bytes, base, order, order, depth, None, None, None,
        )
    }

    /// [`DissectorTable::unit`], for a unit whose carrier named the addresses
    /// its checksum covers.
    #[allow(clippy::too_many_arguments)]
    fn unit_between(
        &self,
        builder: &mut TreeBuilder,
        protocol: &Grammar,
        bytes: &[u8],
        base: u64,
        order: ByteOrder,
        inherited: ByteOrder,
        depth: usize,
        endpoints: Option<&Endpoints>,
        transport: Option<Transport>,
        ports: Option<[PortNumber; 2]>,
    ) -> Result<NodeId, NetError> {
        if depth > self.max_depth {
            return Err(NetError::TooDeep);
        }
        let Some(reader) = self.readers.get(&protocol.name) else {
            // Bytes no reader reads still say the order they are in, where it
            // differs from the order around them.
            let own = fixed_order(protocol).unwrap_or(order);
            return ordered_payload(
                builder,
                base,
                bytes.len(),
                PayloadReason::Undecoded,
                Some(protocol),
                None,
                (own != inherited).then_some(own),
            );
        };
        let order = fixed_order(protocol).unwrap_or(order);
        let mut writer = crate::UnitWriter::new(bytes, base, builder, order)
            .with_version(protocol.version.clone())
            .with_endpoints(endpoints.cloned())
            .with_transport(transport)
            .with_ports(ports);
        let handoff = reader.dissect(&mut writer)?;
        // A header inside IP that hands on the rest (AH) leaves IP's addresses
        // in force but shortens the bytes they are said to cover.
        let inherited_endpoints = endpoints.filter(|_| !handoff.unaddressed);
        let inner_endpoints = handoff.endpoints.clone().or_else(|| {
            inherited_endpoints.map(|outer| Endpoints {
                length: outer.length.saturating_sub(handoff.payload.start),
                ..outer.clone()
            })
        });
        let payload_range = handoff.payload.clone();
        writer.slice(payload_range.clone())?;
        let inner_order = writer.byte_order();
        // A unit states its order when it declared one, or when its grammar
        // fixes one other than the order in force where it is nested — a
        // big-endian packet inside a little-endian capture — so the tree's
        // inherited answer never names an order its fields were not read in.
        let declared = writer
            .declared_byte_order()
            .or((order != inherited).then_some(order));
        let UnitParts {
            header,
            options,
            options_range,
            trailer,
            messages,
            mut attributes,
        } = UnitParts::take(&mut writer);

        let mut children = Vec::new();
        if !header.is_empty() {
            let header_span = covering(builder, &header);
            children.push(builder.push(
                WireNode::Header.node_type(),
                header_span,
                Vec::new(),
                &header,
            )?);
        }
        if let Some(range) = options_range {
            children.push(builder.push(
                WireNode::Options.node_type(),
                span(base + range.start as u64, range.len()),
                Vec::new(),
                &options,
            )?);
        }
        children.extend(messages);
        if !payload_range.is_empty() {
            let inner = &bytes[payload_range.clone()];
            let inner_base = base + payload_range.start as u64;
            let node = self.payload_between(
                builder,
                &handoff.next,
                inner,
                inner_base,
                inner_order,
                inner_order,
                depth + 1,
                inner_endpoints.as_ref(),
                transport,
            )?;
            children.push(node);
        }
        children.extend(trailer);

        attributes.push(language(protocol));
        if let Some(order) = declared {
            attributes.push((
                AttributeKey::ByteOrder.into(),
                AttributeValue::Text(order.name().to_string()),
            ));
        }
        Ok(builder.push(
            WireNode::Unit.node_type(),
            span(base, bytes.len()),
            attributes,
            &children,
        )?)
    }

    /// Reads bytes a unit handed on: as the protocol `next` names when a reader
    /// accepts them, and otherwise as a [`WireNode::Payload`] that says why not.
    ///
    /// A reader's refusal is not an error here: what it pushed is rolled back and
    /// the bytes stay a payload with `reason: malformed` (or `truncated`, when it
    /// ran out of bytes) and the refusal as its `message`.
    pub fn payload(
        &self,
        builder: &mut TreeBuilder,
        next: &Next,
        bytes: &[u8],
        base: u64,
        order: ByteOrder,
        depth: usize,
    ) -> Result<NodeId, NetError> {
        self.payload_between(builder, next, bytes, base, order, order, depth, None, None)
    }

    /// [`DissectorTable::payload`] for a frame whose link type fixes an order
    /// (`order`) other than the capture's (`inherited`): OpenBSD loopback's
    /// big-endian family in a little-endian file. The frame's unit is read in
    /// `order` and states it, so the record header around it keeps the
    /// capture's.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &self,
        builder: &mut TreeBuilder,
        next: &Next,
        bytes: &[u8],
        base: u64,
        order: ByteOrder,
        inherited: ByteOrder,
        depth: usize,
    ) -> Result<NodeId, NetError> {
        self.payload_between(
            builder, next, bytes, base, order, inherited, depth, None, None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn payload_between(
        &self,
        builder: &mut TreeBuilder,
        next: &Next,
        bytes: &[u8],
        base: u64,
        order: ByteOrder,
        inherited: ByteOrder,
        depth: usize,
        endpoints: Option<&Endpoints>,
        carrier: Option<Transport>,
    ) -> Result<NodeId, NetError> {
        let stated = (order != inherited).then_some(order);
        let demux = match next {
            Next::Opaque(reason) => {
                return ordered_payload(builder, base, bytes.len(), *reason, None, None, stated);
            }
            Next::Protocol(demux) => demux,
        };
        // A port demux names the transport; any other handoff keeps the one
        // its carrier rode on, so a second DNS message in one TCP segment is
        // still framed.
        let transport = match demux {
            Demux::Ports { transport, .. } => Some(*transport),
            _ => carrier,
        };
        let ports = match demux {
            Demux::Ports {
                source,
                destination,
                ..
            } => Some([*source, *destination]),
            _ => None,
        };
        let Some(protocol) = demux.resolve(bytes.first().copied()) else {
            return ordered_payload(
                builder,
                base,
                bytes.len(),
                PayloadReason::Unknown,
                None,
                None,
                stated,
            );
        };
        let mark = builder.len();
        match self.unit_between(
            builder, &protocol, bytes, base, order, inherited, depth, endpoints, transport, ports,
        ) {
            Ok(node) => Ok(node),
            Err(NetError::Tree(error)) => Err(NetError::Tree(error)),
            Err(refusal) => {
                builder.truncate(mark);
                let reason = match refusal {
                    NetError::Truncated { .. } => PayloadReason::Truncated,
                    _ => PayloadReason::Malformed,
                };
                let own = fixed_order(&protocol).unwrap_or(order);
                ordered_payload(
                    builder,
                    base,
                    bytes.len(),
                    reason,
                    Some(&protocol),
                    Some(refusal.to_string()),
                    (own != inherited).then_some(own),
                )
            }
        }
    }
}

/// The order a protocol's grammar fixes, if it fixes one.
fn fixed_order(protocol: &Grammar) -> Option<ByteOrder> {
    Protocol::of_grammar(protocol)?
        .byte_order_of(protocol.version.as_ref())
        .fixed()
}

fn language(protocol: &Grammar) -> (String, AttributeValue) {
    (
        AttributeKey::Language.into(),
        AttributeValue::Text(format!("code:{protocol}")),
    )
}

fn span(start: u64, len: usize) -> Span {
    Span::new(start, start + len as u64).expect("a length is not negative")
}

/// The smallest span covering some already-pushed nodes.
fn covering(builder: &TreeBuilder, nodes: &[NodeId]) -> Span {
    let spans = nodes.iter().filter_map(|&id| builder.span_of(id));
    let start = spans.clone().map(|span| span.start).min().unwrap_or(0);
    let end = spans.map(|span| span.end).max().unwrap_or(0);
    Span::new(start, end).expect("min start is at most max end")
}

/// Bytes left as a payload.
pub(crate) fn payload(
    builder: &mut TreeBuilder,
    base: u64,
    len: usize,
    reason: PayloadReason,
    protocol: Option<&Grammar>,
    message: Option<String>,
) -> Result<NodeId, NetError> {
    ordered_payload(builder, base, len, reason, protocol, message, None)
}

/// [`payload`], stating `byte_order` when its bytes are in another order than
/// the one in force around them.
fn ordered_payload(
    builder: &mut TreeBuilder,
    base: u64,
    len: usize,
    reason: PayloadReason,
    protocol: Option<&Grammar>,
    message: Option<String>,
    order: Option<ByteOrder>,
) -> Result<NodeId, NetError> {
    let mut attributes = vec![(
        "reason".to_string(),
        AttributeValue::Text(reason.name().to_string()),
    )];
    if let Some(protocol) = protocol {
        attributes.push(language(protocol));
    }
    if let Some(message) = message {
        attributes.push(("message".to_string(), AttributeValue::Text(message)));
    }
    if let Some(order) = order {
        attributes.push((
            AttributeKey::ByteOrder.into(),
            AttributeValue::Text(order.name().to_string()),
        ));
    }
    Ok(builder.push_leaf(WireNode::Payload.node_type(), span(base, len), attributes)?)
}
