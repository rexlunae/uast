use crate::{BitRange, Endpoints, FieldValue, NetError, PortNumber, Transport};
use std::ops::Range;
use uast_core::{
    AttributeValue, ByteOrder, Grammar, GrammarVersion, NodeId, NodeType, Span, TokenKind,
    TreeBuilder, WireNode,
};

/// What a dissector writes one unit through: reads of the unit's bytes in its
/// byte order, and the header fields, options, trailer and unit facts that
/// become the unit's nodes.
///
/// Offsets are within the unit; spans in the tree are offsets within the whole
/// message or capture, which the writer adds. Reads past the end of the unit
/// are [`NetError::Truncated`], never a panic.
pub struct UnitWriter<'a> {
    bytes: &'a [u8],
    base: u64,
    builder: &'a mut TreeBuilder,
    order: ByteOrder,
    declared: Option<ByteOrder>,
    version: Option<GrammarVersion>,
    endpoints: Option<Endpoints>,
    transport: Option<Transport>,
    ports: Option<[PortNumber; 2]>,
    pub(crate) header: Vec<NodeId>,
    pub(crate) options: Vec<NodeId>,
    pub(crate) options_range: Option<Range<usize>>,
    pub(crate) trailer: Vec<NodeId>,
    pub(crate) messages: Vec<NodeId>,
    pub(crate) attributes: Vec<(String, AttributeValue)>,
}

impl<'a> UnitWriter<'a> {
    pub(crate) fn new(
        bytes: &'a [u8],
        base: u64,
        builder: &'a mut TreeBuilder,
        order: ByteOrder,
    ) -> Self {
        Self {
            bytes,
            base,
            builder,
            order,
            declared: None,
            version: None,
            endpoints: None,
            transport: None,
            ports: None,
            header: Vec::new(),
            options: Vec::new(),
            options_range: None,
            trailer: Vec::new(),
            messages: Vec::new(),
            attributes: Vec::new(),
        }
    }

    /// The version of the protocol the unit was handed on as, when the one
    /// that carries it said: `LINKTYPE_LINUX_SLL2` names version 2 of the
    /// cooked header, where the header's own bytes would be ambiguous.
    pub fn version(&self) -> Option<&GrammarVersion> {
        self.version.as_ref()
    }

    pub(crate) fn with_version(mut self, version: Option<GrammarVersion>) -> Self {
        self.version = version;
        self
    }

    /// The addresses the unit's checksum covers, when the IP packet that
    /// carries it said.
    pub fn endpoints(&self) -> Option<&Endpoints> {
        self.endpoints.as_ref()
    }

    /// The transport whose ports named this unit's protocol, when they did: a
    /// protocol written differently over TCP and UDP (DNS's length prefix)
    /// reads it here.
    pub fn transport(&self) -> Option<Transport> {
        self.transport
    }

    pub(crate) fn with_transport(mut self, transport: Option<Transport>) -> Self {
        self.transport = transport;
        self
    }

    /// The source and destination ports that named this unit's protocol,
    /// when ports did: IKE on 4500 shares the port with UDP-encapsulated
    /// ESP, and on 500 does not.
    pub fn ports(&self) -> Option<[PortNumber; 2]> {
        self.ports
    }

    pub(crate) fn with_ports(mut self, ports: Option<[PortNumber; 2]>) -> Self {
        self.ports = ports;
        self
    }

    pub(crate) fn with_endpoints(mut self, endpoints: Option<Endpoints>) -> Self {
        self.endpoints = endpoints;
        self
    }

    /// The unit's bytes.
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// How many bytes the unit has.
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Whether the unit has no bytes.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// The byte order multi-byte reads use: the protocol's fixed order, or
    /// the one it inherited or declared.
    pub fn byte_order(&self) -> ByteOrder {
        self.order
    }

    /// The byte order the unit itself declared, if it did.
    pub fn declared_byte_order(&self) -> Option<ByteOrder> {
        self.declared
    }

    /// Records that this unit's bytes say which order it is written in (a
    /// pcap magic number, a DCE/RPC data representation). Later reads use it,
    /// the unit carries a `byte_order` attribute, and units nested in it that
    /// fix no order of their own inherit it.
    pub fn declare_byte_order(&mut self, order: ByteOrder) {
        self.order = order;
        self.declared = Some(order);
    }

    /// The bytes at `range`, or [`NetError::Truncated`].
    pub fn slice(&self, range: Range<usize>) -> Result<&'a [u8], NetError> {
        if range.start > range.end || range.end > self.bytes.len() {
            return Err(NetError::Truncated {
                offset: range.start,
                needed: range.end.saturating_sub(range.start),
                available: self.bytes.len(),
            });
        }
        Ok(&self.bytes[range])
    }

    /// The byte at `offset`.
    pub fn u8(&self, offset: usize) -> Result<u8, NetError> {
        Ok(self.slice(offset..offset + 1)?[0])
    }

    /// The 16-bit value at `offset`, in the unit's byte order.
    pub fn u16(&self, offset: usize) -> Result<u16, NetError> {
        self.u16_in(offset, self.order)
    }

    /// The 32-bit value at `offset`, in the unit's byte order.
    pub fn u32(&self, offset: usize) -> Result<u32, NetError> {
        self.u32_in(offset, self.order)
    }

    /// The 64-bit value at `offset`, in the unit's byte order.
    pub fn u64(&self, offset: usize) -> Result<u64, NetError> {
        self.u64_in(offset, self.order)
    }

    /// The 16-bit value at `offset`, in a stated order.
    pub fn u16_in(&self, offset: usize, order: ByteOrder) -> Result<u16, NetError> {
        let bytes = self.slice(offset..offset + 2)?;
        Ok(order.read_u16(bytes).expect("2 bytes were sliced"))
    }

    /// The 32-bit value at `offset`, in a stated order.
    pub fn u32_in(&self, offset: usize, order: ByteOrder) -> Result<u32, NetError> {
        let bytes = self.slice(offset..offset + 4)?;
        Ok(order.read_u32(bytes).expect("4 bytes were sliced"))
    }

    /// The 64-bit value at `offset`, in a stated order.
    pub fn u64_in(&self, offset: usize, order: ByteOrder) -> Result<u64, NetError> {
        let bytes = self.slice(offset..offset + 8)?;
        Ok(order.read_u64(bytes).expect("8 bytes were sliced"))
    }

    /// A header field over `range`.
    pub fn field(
        &mut self,
        name: &str,
        range: Range<usize>,
        value: impl Into<FieldValue>,
    ) -> Result<NodeId, NetError> {
        let id = self.make_field(name, range, value)?;
        self.header.push(id);
        Ok(id)
    }

    /// A header field over `range` whose bytes are in `order`, which is
    /// recorded only when it differs from the unit's: a little-endian CRC under
    /// a big-endian header changes what the bytes mean.
    pub fn field_in(
        &mut self,
        name: &str,
        range: Range<usize>,
        value: impl Into<FieldValue>,
        order: ByteOrder,
    ) -> Result<NodeId, NetError> {
        let mut attributes = field_attributes(name, value.into());
        if order != self.order {
            attributes.push((
                "byte_order".to_string(),
                AttributeValue::Text(order.name().to_string()),
            ));
        }
        let id = self.push_leaf(range, attributes)?;
        self.header.push(id);
        Ok(id)
    }

    /// A header field narrower than its bytes.
    pub fn bit_field(
        &mut self,
        name: &str,
        range: Range<usize>,
        bits: BitRange,
        value: impl Into<FieldValue>,
    ) -> Result<NodeId, NetError> {
        let id = self.make_bit_field(name, range, bits, value)?;
        self.header.push(id);
        Ok(id)
    }

    /// A header field that packs several narrower ones, such as a flags byte
    /// or IPv4's version and header length. The word over `range` is read in
    /// the unit's byte order, and subfields are numbered from the most
    /// significant bit of its value, as protocol diagrams number them; for a
    /// little-endian protocol that is the last byte's top bit.
    pub fn packed(
        &mut self,
        name: &str,
        range: Range<usize>,
        subfields: &[(&str, BitRange)],
    ) -> Result<(NodeId, u64), NetError> {
        let bytes = self.slice(range.clone())?;
        if bytes.len() > 8 {
            return Err(NetError::Malformed(format!(
                "{name} packs {} bytes, more than a 64-bit word",
                bytes.len()
            )));
        }
        let fold = |word: u64, &byte: &u8| (word << 8) | u64::from(byte);
        let word = match self.order {
            ByteOrder::Big => bytes.iter().fold(0, fold),
            ByteOrder::Little => bytes.iter().rev().fold(0, fold),
        };
        let width = (bytes.len() * 8) as u32;
        let mut children = Vec::with_capacity(subfields.len());
        for (subname, bits) in subfields {
            let value = bits.extract(word, width).ok_or_else(|| {
                NetError::Malformed(format!("{name}.{subname} does not fit in {width} bits"))
            })?;
            children.push(self.make_bit_field(subname, range.clone(), *bits, value)?);
        }
        let span = self.span(range)?;
        let id = self.builder.push(
            WireNode::Field.node_type(),
            span,
            field_attributes(name, FieldValue::Unsigned(word)),
            &children,
        )?;
        self.header.push(id);
        Ok((id, word))
    }

    /// A field that is not appended anywhere yet, for an option's contents.
    pub fn make_field(
        &mut self,
        name: &str,
        range: Range<usize>,
        value: impl Into<FieldValue>,
    ) -> Result<NodeId, NetError> {
        self.push_leaf(range, field_attributes(name, value.into()))
    }

    /// A narrower-than-a-byte field that is not appended anywhere yet.
    pub fn make_bit_field(
        &mut self,
        name: &str,
        range: Range<usize>,
        bits: BitRange,
        value: impl Into<FieldValue>,
    ) -> Result<NodeId, NetError> {
        let width = (range.end.saturating_sub(range.start) * 8) as u32;
        if bits.offset + bits.bits > width {
            return Err(NetError::Malformed(format!(
                "{name} is {} bits at bit {}, outside its {width} bits",
                bits.bits, bits.offset
            )));
        }
        let mut attributes = field_attributes(name, value.into());
        attributes.push((
            "bit_offset".to_string(),
            AttributeValue::Integer(bits.offset.into()),
        ));
        attributes.push((
            "bits".to_string(),
            AttributeValue::Integer(bits.bits.into()),
        ));
        self.push_leaf(range, attributes)
    }

    /// One option over `range`, of kind `kind`, holding `fields` made with
    /// [`UnitWriter::make_field`]. Options are listed in the order written.
    pub fn option(
        &mut self,
        kind: impl Into<FieldValue>,
        range: Range<usize>,
        fields: &[NodeId],
    ) -> Result<NodeId, NetError> {
        let id = self.make_option(kind, range.clone(), fields)?;
        self.push_option(id, range);
        Ok(id)
    }

    /// Appends an option made with [`UnitWriter::node`] — to state facts
    /// about it besides its kind — over `range`, as [`UnitWriter::option`]
    /// appends one it makes.
    pub fn push_option(&mut self, option: NodeId, range: Range<usize>) {
        self.options.push(option);
        self.options_range = Some(match self.options_range.take() {
            Some(known) => known.start.min(range.start)..known.end.max(range.end),
            None => range,
        });
    }

    /// An option that is not appended anywhere yet, for an option that holds
    /// options of its own, as an IPv6 extension header holds its TLVs.
    pub fn make_option(
        &mut self,
        kind: impl Into<FieldValue>,
        range: Range<usize>,
        children: &[NodeId],
    ) -> Result<NodeId, NetError> {
        let span = self.span(range)?;
        Ok(self.builder.push(
            WireNode::Option.node_type(),
            span,
            vec![("kind".to_string(), kind.into().into_attribute())],
            children,
        )?)
    }

    /// A field after the payload: padding, a frame check sequence.
    pub fn trailer(
        &mut self,
        name: &str,
        range: Range<usize>,
        value: impl Into<FieldValue>,
    ) -> Result<NodeId, NetError> {
        let id = self.make_field(name, range, value)?;
        self.trailer.push(id);
        Ok(id)
    }

    /// A token over `range`: text protocols keep every byte of a message in
    /// exactly one token, as spec 0001 asks of any lossless tree.
    pub fn token(&mut self, kind: TokenKind, range: Range<usize>) -> Result<NodeId, NetError> {
        let span = self.span(range)?;
        Ok(self.builder.push_leaf(
            NodeType::TOKEN,
            span,
            vec![(
                "kind".to_string(),
                AttributeValue::Text(kind.as_str().to_string()),
            )],
        )?)
    }

    /// A node of a text protocol — a message, a start line, a header field,
    /// a body — over `range`, with facts about it and its children.
    pub fn node(
        &mut self,
        kind: WireNode,
        range: Range<usize>,
        facts: Vec<(&str, FieldValue)>,
        children: &[NodeId],
    ) -> Result<NodeId, NetError> {
        let span = self.span(range)?;
        let attributes = facts
            .into_iter()
            .map(|(key, value)| (key.to_string(), value.into_attribute()))
            .collect();
        Ok(self
            .builder
            .push(kind.node_type(), span, attributes, children)?)
    }

    /// Bytes inside a message that stay bytes — a body no reader here
    /// decodes — and why, naming their protocol when it is known.
    pub fn make_payload(
        &mut self,
        range: Range<usize>,
        reason: crate::PayloadReason,
        protocol: Option<&Grammar>,
    ) -> Result<NodeId, NetError> {
        self.slice(range.clone())?;
        crate::dissector_table::payload(
            self.builder,
            self.base + range.start as u64,
            range.len(),
            reason,
            protocol,
            None,
        )
    }

    /// Appends a message made with [`UnitWriter::node`] to the unit, after its
    /// header and options. A text protocol's unit is its messages.
    pub fn message(&mut self, message: NodeId) {
        self.messages.push(message);
    }

    /// How many nodes the tree holds so far, to roll back to when an attempt
    /// to read some bytes one way fails and they are read another.
    pub(crate) fn mark(&self) -> usize {
        self.builder.len()
    }

    /// Drops every node pushed since `mark`.
    pub(crate) fn rollback(&mut self, mark: usize) {
        self.builder.truncate(mark);
    }

    /// A fact about the unit as a whole: a checksum's verdict, a message type's name.
    pub fn attribute(&mut self, key: &str, value: impl Into<FieldValue>) {
        self.attributes
            .push((key.to_string(), value.into().into_attribute()));
    }

    /// Where the options written so far end, within the unit.
    pub(crate) fn options_range_end(&self) -> Option<usize> {
        self.options_range.as_ref().map(|range| range.end)
    }

    /// The fields, options, trailer and facts written, for a reader that
    /// assembles its own nodes rather than going through the table's driver.
    pub(crate) fn finish(mut self) -> crate::unit_parts::UnitParts {
        crate::unit_parts::UnitParts::take(&mut self)
    }

    /// The span of `range` in the message.
    pub(crate) fn span(&self, range: Range<usize>) -> Result<Span, NetError> {
        self.slice(range.clone())?;
        Ok(
            Span::new(self.base + range.start as u64, self.base + range.end as u64)
                .expect("a checked range is ordered"),
        )
    }

    fn push_leaf(
        &mut self,
        range: Range<usize>,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Result<NodeId, NetError> {
        let span = self.span(range)?;
        Ok(self
            .builder
            .push_leaf(WireNode::Field.node_type(), span, attributes)?)
    }
}

fn field_attributes(name: &str, value: FieldValue) -> Vec<(String, AttributeValue)> {
    vec![
        ("name".to_string(), AttributeValue::Text(name.to_string())),
        ("value".to_string(), value.into_attribute()),
    ]
}
