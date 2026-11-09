//! The driver, exercised with small readers written for the tests. The real
//! readers arrive protocol by protocol; these only need the shapes they share.

use crate::{
    BitRange, Demux, Dissector, DissectorTable, EtherType, Handoff, IpProtocolNumber, NetError,
    PayloadReason, UnitWriter, internet_checksum, uncovered,
};
use uast_core::{AttributeValue, ByteOrder, GrammarName, NodeId, Tree, WireNode};

fn name(text: &str) -> GrammarName {
    text.parse().expect("listed")
}

/// Ethernet-shaped: two addresses, a type, and a four-byte check sequence.
struct Frame;

impl Dissector for Frame {
    fn protocol(&self) -> GrammarName {
        name("ethernet")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("destination", 0..6, "ff:ff:ff:ff:ff:ff")?;
        unit.field("source", 6..12, "00:1b:21:3a:4f:5c")?;
        let ether_type = unit.u16(12)?;
        unit.field("ether_type", 12..14, ether_type)?;
        let end = unit.len().checked_sub(4).ok_or(NetError::Truncated {
            offset: 14,
            needed: 4,
            available: unit.len(),
        })?;
        unit.trailer("fcs", end..unit.len(), unit.u32(end)?)?;
        Ok(Handoff::to(
            14..end,
            Demux::EtherType(EtherType(ether_type)),
        ))
    }
}

/// IPv4-shaped: a packed version and length, a protocol, and a checksum.
struct Ip;

impl Dissector for Ip {
    fn protocol(&self) -> GrammarName {
        name("ipv4")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, word) = unit.packed(
            "version_ihl",
            0..1,
            &[
                ("version", BitRange::new(0, 4).unwrap()),
                ("ihl", BitRange::new(4, 4).unwrap()),
            ],
        )?;
        if word >> 4 != 4 {
            return Err(NetError::Malformed(format!("version {}", word >> 4)));
        }
        let protocol = unit.u8(1)?;
        unit.field("protocol", 1..2, protocol)?;
        unit.field("checksum", 2..4, unit.u16(2)?)?;
        let header = unit.slice(0..4)?;
        unit.attribute("checksum_valid", internet_checksum(&[header]) == 0);
        Ok(Handoff::to(
            4..unit.len(),
            Demux::IpProtocol(IpProtocolNumber(protocol)),
        ))
    }
}

/// UDP-shaped: refuses anything shorter than its header.
struct Udp;

impl Dissector for Udp {
    fn protocol(&self) -> GrammarName {
        name("udp")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("source_port", 0..2, unit.u16(0)?)?;
        unit.field("destination_port", 2..4, unit.u16(2)?)?;
        unit.field("length", 4..6, unit.u16(4)?)?;
        Ok(Handoff::opaque(6..unit.len(), PayloadReason::Data))
    }
}

/// Declares its own byte order in its first byte, as DCE/RPC does, and hands
/// on to a protocol that fixes none.
struct Declaring;

impl Dissector for Declaring {
    fn protocol(&self) -> GrammarName {
        name("dce-rpc")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let label = unit.u8(0)?;
        let order = if label & 0x10 != 0 {
            ByteOrder::Little
        } else {
            ByteOrder::Big
        };
        unit.declare_byte_order(order);
        unit.field("data_representation", 0..1, label)?;
        unit.field("length", 1..3, unit.u16(1)?)?;
        // A field written big end first whatever the unit declared.
        unit.field_in("crc", 3..5, unit.u16_in(3, ByteOrder::Big)?, ByteOrder::Big)?;
        Ok(Handoff::to(
            5..unit.len(),
            Demux::Grammar("bsd-loopback".parse().unwrap()),
        ))
    }
}

/// BSD loopback: a four-byte family in whatever order it inherits.
struct Loopback;

impl Dissector for Loopback {
    fn protocol(&self) -> GrammarName {
        name("bsd-loopback")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("family", 0..4, unit.u32(0)?)?;
        Ok(Handoff::none())
    }
}

/// A tunnel that claims to carry itself, forever.
struct Tunnel;

impl Dissector for Tunnel {
    fn protocol(&self) -> GrammarName {
        name("ipip")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("marker", 0..1, unit.u8(0)?)?;
        Ok(Handoff::to(
            1..unit.len(),
            Demux::IpProtocol(IpProtocolNumber(4)),
        ))
    }
}

fn table() -> DissectorTable {
    DissectorTable::new()
        .with(Frame)
        .with(Ip)
        .with(Udp)
        .with(Declaring)
        .with(Loopback)
        .with(Tunnel)
}

fn text<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t str> {
    tree.node(id)
        .attribute(key)
        .and_then(AttributeValue::as_text)
}

fn kind(tree: &Tree, id: NodeId) -> Option<WireNode> {
    WireNode::from_type(tree.node(id).node_type)
}

fn children_of(tree: &Tree, id: NodeId, wanted: WireNode) -> Vec<NodeId> {
    tree.node(id)
        .children
        .iter()
        .copied()
        .filter(|&child| kind(tree, child) == Some(wanted))
        .collect()
}

/// An Ethernet frame holding an IPv4-shaped packet holding a UDP-shaped one.
fn frame(protocol: u8, inner: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0xFF; 6];
    bytes.extend([0x00, 0x1B, 0x21, 0x3A, 0x4F, 0x5C, 0x08, 0x00]);
    let mut header = [0x45, protocol, 0x00, 0x00];
    let sum = internet_checksum(&[&header]).to_be_bytes();
    header[2] = sum[0];
    header[3] = sum[1];
    bytes.extend(header);
    bytes.extend(inner);
    bytes.extend([0xDE, 0xAD, 0xBE, 0xEF]);
    bytes
}

#[test]
fn units_nest_by_what_each_says_its_payload_is() {
    let bytes = frame(17, &[0x30, 0x39, 0x00, 0x35, 0x00, 0x08, b'h', b'i']);
    let tree = table()
        .dissect(&"ethernet".parse().unwrap(), &bytes)
        .expect("reads");
    tree.check().expect("well-formed");

    let ethernet = tree.body().expect("body");
    assert_eq!(kind(&tree, ethernet), Some(WireNode::Unit));
    assert_eq!(text(&tree, ethernet, "language"), Some("code:ethernet"));
    let ip = children_of(&tree, ethernet, WireNode::Unit)[0];
    assert_eq!(text(&tree, ip, "language"), Some("code:ipv4"));
    assert_eq!(
        tree.node(ip).attribute("checksum_valid"),
        Some(&AttributeValue::Flag(true))
    );
    let udp = children_of(&tree, ip, WireNode::Unit)[0];
    assert_eq!(text(&tree, udp, "language"), Some("code:udp"));
    assert_eq!(
        (tree.node(udp).span.start, tree.node(udp).span.end),
        (18, 26)
    );
    let data = children_of(&tree, udp, WireNode::Payload)[0];
    assert_eq!(text(&tree, data, "reason"), Some("data"));

    // The frame check sequence comes after the payload, as on the wire.
    let last = *tree.node(ethernet).children.last().unwrap();
    assert_eq!(text(&tree, last, "name"), Some("fcs"));

    // Every byte is in a field, an option or a payload, and a reader that
    // skips bytes is caught.
    assert_eq!(uncovered(&tree, bytes.len() as u64), vec![]);
    assert_eq!(uncovered(&tree, bytes.len() as u64 + 3), vec![30..33]);
}

#[test]
fn packed_fields_say_where_their_bits_are() {
    let bytes = frame(17, &[0, 0, 0, 0, 0, 6]);
    let tree = table()
        .dissect(&"ethernet".parse().unwrap(), &bytes)
        .unwrap();
    let ethernet = tree.body().unwrap();
    let ip = children_of(&tree, ethernet, WireNode::Unit)[0];
    let header = children_of(&tree, ip, WireNode::Header)[0];
    let packed = tree.node(header).children[0];
    assert_eq!(text(&tree, packed, "name"), Some("version_ihl"));
    let ihl = tree.node(packed).children[1];
    let node = tree.node(ihl);
    assert_eq!(node.attribute("value"), Some(&AttributeValue::Integer(5)));
    assert_eq!(
        node.attribute("bit_offset"),
        Some(&AttributeValue::Integer(4))
    );
    assert_eq!(node.attribute("bits"), Some(&AttributeValue::Integer(4)));
    assert_eq!((node.span.start, node.span.end), (14, 15));
}

#[test]
fn what_cannot_be_read_stays_bytes_and_says_why() {
    let table = table();
    let ethernet = "ethernet".parse().unwrap();

    // A UDP-shaped unit too short for its header is refused, and the IP unit
    // around it stands.
    let refused = frame(17, &[0x30]);
    let tree = table.dissect(&ethernet, &refused).unwrap();
    let ip = children_of(&tree, tree.body().unwrap(), WireNode::Unit)[0];
    let payload = children_of(&tree, ip, WireNode::Payload)[0];
    assert_eq!(text(&tree, payload, "reason"), Some("truncated"));
    assert_eq!(text(&tree, payload, "language"), Some("code:udp"));
    assert!(
        text(&tree, payload, "message")
            .unwrap()
            .starts_with("truncated")
    );
    assert_eq!(uncovered(&tree, refused.len() as u64), vec![]);

    // TCP is known and has no reader here.
    let tree = table.dissect(&ethernet, &frame(6, &[1, 2, 3])).unwrap();
    let ip = children_of(&tree, tree.body().unwrap(), WireNode::Unit)[0];
    let payload = children_of(&tree, ip, WireNode::Payload)[0];
    assert_eq!(text(&tree, payload, "reason"), Some("undecoded"));
    assert_eq!(text(&tree, payload, "language"), Some("code:tcp"));

    // Protocol 253 is reserved for experiments: nobody knows what it is.
    let tree = table.dissect(&ethernet, &frame(253, &[1])).unwrap();
    let ip = children_of(&tree, tree.body().unwrap(), WireNode::Unit)[0];
    let payload = children_of(&tree, ip, WireNode::Payload)[0];
    assert_eq!(text(&tree, payload, "reason"), Some("unknown"));
    assert_eq!(text(&tree, payload, "language"), None);

    // The outermost unit's refusal is the caller's error.
    assert!(matches!(
        table.dissect(&ethernet, &[0; 10]),
        Err(NetError::Truncated { .. })
    ));
}

#[test]
fn a_declared_byte_order_is_recorded_and_inherited() {
    let table = table();
    let dce = "dce-rpc".parse().unwrap();
    let little = [0x10, 0x34, 0x12, 0xAB, 0xCD, 0x02, 0x00, 0x00, 0x00];
    let tree = table.dissect(&dce, &little).unwrap();
    let unit = tree.body().unwrap();
    assert_eq!(text(&tree, unit, "byte_order"), Some("little"));
    let header = children_of(&tree, unit, WireNode::Header)[0];
    let fields = &tree.node(header).children;
    assert_eq!(
        tree.node(fields[1]).attribute("value"),
        Some(&AttributeValue::Integer(0x1234))
    );
    // A field in another order than the unit's says so; the others do not.
    assert_eq!(text(&tree, fields[2], "byte_order"), Some("big"));
    assert_eq!(text(&tree, fields[1], "byte_order"), None);
    // The loopback unit fixes no order, so it reads in the one it inherited,
    // and does not restate it.
    let loopback = children_of(&tree, unit, WireNode::Unit)[0];
    assert_eq!(text(&tree, loopback, "byte_order"), None);
    let family = tree
        .node(children_of(&tree, loopback, WireNode::Header)[0])
        .children[0];
    assert_eq!(
        tree.node(family).attribute("value"),
        Some(&AttributeValue::Integer(2))
    );

    let big = [0x00, 0x12, 0x34, 0xAB, 0xCD, 0x00, 0x00, 0x00, 0x02];
    let tree = table.dissect(&dce, &big).unwrap();
    let unit = tree.body().unwrap();
    assert_eq!(text(&tree, unit, "byte_order"), Some("big"));
    let header = children_of(&tree, unit, WireNode::Header)[0];
    let crc = tree.node(header).children[2];
    assert_eq!(
        text(&tree, crc, "byte_order"),
        None,
        "the same order as the unit's"
    );
}

#[test]
fn a_tunnel_inside_itself_stops_at_the_depth_limit() {
    let bytes = vec![0x01; 100];
    let tree = table()
        .dissect(&"ipip".parse().unwrap(), &bytes)
        .expect("the innermost refusal is a payload, not a failure");
    tree.check().expect("well-formed");
    assert_eq!(uncovered(&tree, bytes.len() as u64), vec![]);
    let mut unit = tree.body().unwrap();
    let mut depth = 0;
    while let Some(&inner) = children_of(&tree, unit, WireNode::Unit).first() {
        unit = inner;
        depth += 1;
    }
    assert_eq!(depth, DissectorTable::MAX_DEPTH);
    let payload = children_of(&tree, unit, WireNode::Payload)[0];
    assert_eq!(
        text(&tree, payload, "message"),
        Some("units nest too deeply")
    );
}
