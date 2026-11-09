//! The driver, exercised with small readers written for the tests. The real
//! readers arrive protocol by protocol; these only need the shapes they share.

mod declaring;
mod frame;
mod ip;
mod loopback;
mod tunnel;
mod udp;

use declaring::Declaring;
use frame::Frame;
use ip::Ip;
use loopback::Loopback;
use tunnel::Tunnel;
use udp::Udp;

use crate::{DissectorTable, NetError, internet_checksum, uncovered};
use uast_core::{AttributeValue, ByteOrder, GrammarName, NodeId, Tree, WireNode};

pub(super) fn name(text: &str) -> GrammarName {
    text.parse().expect("listed")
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
fn a_fixed_order_nested_under_another_says_so() {
    // Little-endian DCE/RPC, then loopback in the inherited order, then an
    // IPv4-shaped packet, which IPv4's grammar fixes as big-endian.
    let bytes = [
        0x10, 0x34, 0x12, 0xAB, 0xCD, 0x02, 0x00, 0x00, 0x00, 0x45, 0x11, 0x00, 0x00,
    ];
    let tree = table()
        .dissect(&"dce-rpc".parse().unwrap(), &bytes)
        .unwrap();
    let unit = tree.body().unwrap();
    let loopback = children_of(&tree, unit, WireNode::Unit)[0];
    let ip = children_of(&tree, loopback, WireNode::Unit)[0];
    assert_eq!(text(&tree, ip, "byte_order"), Some("big"));
    let field = tree
        .node(children_of(&tree, ip, WireNode::Header)[0])
        .children[1];
    assert_eq!(tree.byte_order_of(field), Ok(Some(ByteOrder::Big)));
    assert_eq!(tree.byte_order_of(loopback), Ok(Some(ByteOrder::Little)));
}

#[test]
fn raw_captures_go_by_ip_version_and_ports_by_transport() {
    use crate::{Demux, LinkType, PortNumber, Transport};
    let raw = Demux::LinkType(LinkType::RAW);
    assert_eq!(raw.resolve(Some(0x45)).unwrap().name.as_str(), "ipv4");
    assert_eq!(raw.resolve(Some(0x60)).unwrap().name.as_str(), "ipv6");
    assert_eq!(raw.resolve(Some(0x00)), None);
    let dns = PortNumber(53);
    assert_eq!(
        PortNumber::conversation(dns, dns, Transport::Udp)
            .unwrap()
            .name
            .as_str(),
        "dns"
    );
    assert_eq!(
        PortNumber::conversation(dns, dns, Transport::Sctp),
        None,
        "a TCP and UDP port says nothing of SCTP"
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

#[test]
fn openbsd_loopback_frames_are_big_endian_in_any_capture() {
    // Little-endian files of LINKTYPE_LOOP, whose family is 00 00 00 02.
    let bytes = include_bytes!("../../tests/data/loop.pcap");
    let capture = crate::PcapCapture::read(bytes).expect("a pcap");
    assert_eq!(capture.link_type, crate::LinkType::LOOP);
    let tree = capture.to_tree(bytes, &table()).expect("a tree");
    let bytes = include_bytes!("../../tests/data/meta.pcapng");
    let capture = crate::PcapngCapture::read(bytes).expect("a pcapng");
    let next = capture.to_tree(bytes, &table()).expect("a tree");
    for tree in [tree, next] {
        tree.check().expect("well-formed");
        let field = |name: &str| {
            tree.pre_order_ids()
                .into_iter()
                .find(|&id| text(&tree, id, "name") == Some(name))
                .unwrap_or_else(|| panic!("a {name} field"))
        };
        let family = field("family");
        assert_eq!(
            tree.node(family).attribute("value"),
            Some(&AttributeValue::Integer(2))
        );
        // The frame states its order; the record around it keeps the file's.
        assert_eq!(tree.byte_order_of(family).ok(), Some(Some(ByteOrder::Big)));
        assert_eq!(
            tree.byte_order_of(field("captured_length")).ok(),
            Some(Some(ByteOrder::Little))
        );
        let units: Vec<_> = tree
            .pre_order_ids()
            .into_iter()
            .filter(|&id| text(&tree, id, "language") == Some("code:ipv4"))
            .collect();
        assert_eq!(units.len(), 1, "the frame reaches IPv4");
    }
}
