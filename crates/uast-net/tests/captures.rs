//! Capture files written by Wireshark's own tools (text2pcap, editcap), read
//! back without any frame readers registered: what is under test here is the
//! capture formats, so each frame is a payload that names its link protocol.

use uast_core::{AttributeValue, ByteOrder, FileFormat, NodeId, Tree, WireNode};
use uast_net::{
    DissectorTable, LinkType, PcapCapture, PcapngBlockKind, PcapngCapture, SnoopCapture,
    SnoopDatalink, TimeResolution, read_capture, uncovered,
};

fn data(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn text<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t str> {
    tree.node(id)
        .attribute(key)
        .and_then(AttributeValue::as_text)
}

fn kind(tree: &Tree, id: NodeId) -> Option<WireNode> {
    WireNode::from_type(tree.node(id).node_type)
}

fn all(tree: &Tree, wanted: WireNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| kind(tree, id) == Some(wanted))
        .collect()
}

fn field(tree: &Tree, parent: NodeId, name: &str) -> Option<AttributeValue> {
    tree.subtree_ids(parent)
        .into_iter()
        .find(|&id| kind(tree, id) == Some(WireNode::Field) && text(tree, id, "name") == Some(name))
        .and_then(|id| tree.node(id).attribute("value").cloned())
}

/// The checks every capture tree passes: well-formed, every byte accounted
/// for, and both frames present as payloads that name Ethernet.
fn check_frames(tree: &Tree, len: usize) {
    tree.check().expect("well-formed");
    assert_eq!(
        uncovered(tree, len as u64),
        vec![],
        "every byte is in the tree"
    );
    let packets = all(tree, WireNode::Packet);
    assert_eq!(packets.len(), 2);
    let frames = all(tree, WireNode::Payload)
        .into_iter()
        .filter(|&id| text(tree, id, "language") == Some("code:ethernet"))
        .collect::<Vec<_>>();
    assert_eq!(frames.len(), 2);
    for &frame in &frames {
        assert_eq!(text(tree, frame, "reason"), Some("undecoded"));
    }
    let first = tree.node(frames[0]).span;
    assert_eq!(first.end - first.start, 47);
}

#[test]
fn pcap_in_either_byte_order_says_the_same_thing() {
    let table = DissectorTable::new();
    let little = data("two.pcap");
    let big = data("two-be.pcap");
    assert_eq!(FileFormat::of_magic(&little), Some(FileFormat::Pcap));
    assert_eq!(FileFormat::of_magic(&big), Some(FileFormat::Pcap));

    let a = PcapCapture::read(&little).unwrap();
    let b = PcapCapture::read(&big).unwrap();
    assert_eq!(a.byte_order, ByteOrder::Little);
    assert_eq!(b.byte_order, ByteOrder::Big);
    assert_eq!(
        a.records, b.records,
        "the same packets, whichever order wrote them"
    );
    assert_eq!(
        (a.version, a.link_type, a.snap_length),
        ((2, 4), LinkType::ETHERNET, 262_144)
    );
    assert_eq!(a.records[0].captured, 47);
    assert_eq!(a.records[1].captured, 42);

    for (bytes, order) in [(&little, "little"), (&big, "big")] {
        let tree = PcapCapture::read(bytes)
            .unwrap()
            .to_tree(bytes, &table)
            .unwrap();
        let capture = tree.body().unwrap();
        assert_eq!(text(&tree, capture, "byte_order"), Some(order));
        assert_eq!(text(&tree, capture, "language"), Some("code:pcap"));
        assert_eq!(
            field(&tree, capture, "snap_length"),
            Some(AttributeValue::Integer(262_144))
        );
        check_frames(&tree, bytes.len());
    }
}

#[test]
fn nanosecond_pcap_counts_the_same_instants() {
    let micro = PcapCapture::read(&data("two.pcap")).unwrap();
    let nano = PcapCapture::read(&data("two-ns.pcap")).unwrap();
    assert_eq!(micro.resolution, TimeResolution::MICROSECONDS);
    assert_eq!(nano.resolution, TimeResolution::NANOSECONDS);
    for (m, n) in micro.records.iter().zip(&nano.records) {
        assert_eq!(
            m.timestamp_ns(micro.resolution),
            n.timestamp_ns(nano.resolution)
        );
    }
    assert_eq!(
        micro.records[1].timestamp_ns(micro.resolution).unwrap()
            - micro.records[0].timestamp_ns(micro.resolution).unwrap(),
        1_000
    );
}

#[test]
fn a_snap_length_keeps_less_than_the_wire_carried() {
    let bytes = data("two-snap20.pcap");
    let capture = PcapCapture::read(&bytes).unwrap();
    assert_eq!(capture.snap_length, 20);
    assert_eq!(
        (capture.records[0].captured, capture.records[0].original),
        (20, 47)
    );
    let tree = capture.to_tree(&bytes, &DissectorTable::new()).unwrap();
    assert_eq!(uncovered(&tree, bytes.len() as u64), vec![]);
}

#[test]
fn a_capture_cut_off_mid_record_keeps_what_it_has() {
    let mut bytes = data("two.pcap");
    bytes.truncate(bytes.len() - 5);
    let capture = PcapCapture::read(&bytes).unwrap();
    assert_eq!(capture.records.len(), 1);
    let tree = capture.to_tree(&bytes, &DissectorTable::new()).unwrap();
    tree.check().unwrap();
    assert_eq!(uncovered(&tree, bytes.len() as u64), vec![]);
    let tail = *tree.node(tree.body().unwrap()).children.last().unwrap();
    assert_eq!(text(&tree, tail, "reason"), Some("truncated"));

    assert!(PcapCapture::read(&bytes[..10]).is_err());
    assert!(
        PcapCapture::read(&[0u8; 24]).is_err(),
        "no magic, no capture"
    );
}

#[test]
fn pcapng_blocks_options_and_packets() {
    let bytes = data("two.pcapng");
    assert_eq!(FileFormat::of_magic(&bytes), Some(FileFormat::Pcapng));
    let capture = PcapngCapture::read(&bytes).unwrap();
    assert_eq!(capture.sections.len(), 1);
    let section = &capture.sections[0];
    assert_eq!(section.byte_order, ByteOrder::Little);
    assert_eq!(section.version, (1, 0));
    assert_eq!(section.interfaces.len(), 1);
    assert_eq!(section.interfaces[0].link_type, LinkType::ETHERNET);
    let kinds: Vec<_> = section.blocks.iter().map(|block| block.kind).collect();
    assert_eq!(
        kinds,
        [
            PcapngBlockKind::InterfaceDescription,
            PcapngBlockKind::EnhancedPacket,
            PcapngBlockKind::EnhancedPacket
        ]
    );

    let tree = capture.to_tree(&bytes, &DissectorTable::new()).unwrap();
    check_frames(&tree, bytes.len());
    let section_node = tree.node(tree.body().unwrap()).children[0];
    assert_eq!(text(&tree, section_node, "byte_order"), Some("little"));
    // The section header's user-application option is text.
    let userappl = all(&tree, WireNode::Option)
        .into_iter()
        .find(|&id| tree.node(id).attribute("kind") == Some(&AttributeValue::Integer(4)))
        .expect("shb_userappl");
    let value = field(&tree, userappl, "value").unwrap();
    assert!(value.as_text().unwrap().starts_with("Editcap"), "{value:?}");
}

/// A minimal pcapng section in either byte order: a section header, an
/// Ethernet interface, and one enhanced packet block holding `frame`.
fn section(order: ByteOrder, frame: &[u8]) -> Vec<u8> {
    let u16b = |v: u16| match order {
        ByteOrder::Big => v.to_be_bytes(),
        ByteOrder::Little => v.to_le_bytes(),
    };
    let u32b = |v: u32| match order {
        ByteOrder::Big => v.to_be_bytes(),
        ByteOrder::Little => v.to_le_bytes(),
    };
    let mut out = Vec::new();
    out.extend([0x0A, 0x0D, 0x0D, 0x0A]);
    out.extend(u32b(28));
    out.extend(u32b(0x1A2B_3C4D));
    out.extend(u16b(1));
    out.extend(u16b(0));
    out.extend([0xFF; 8]);
    out.extend(u32b(28));
    out.extend(u32b(1));
    out.extend(u32b(20));
    out.extend(u16b(1));
    out.extend(u16b(0));
    out.extend(u32b(0));
    out.extend(u32b(20));
    let padded = frame.len().div_ceil(4) * 4;
    let length = (32 + padded) as u32;
    out.extend(u32b(6));
    out.extend(u32b(length));
    out.extend(u32b(0));
    out.extend(u32b(0));
    out.extend(u32b(1));
    out.extend(u32b(frame.len() as u32));
    out.extend(u32b(frame.len() as u32));
    out.extend(frame);
    out.extend(vec![0; padded - frame.len()]);
    out.extend(u32b(length));
    out
}

#[test]
fn each_pcapng_section_has_its_own_byte_order() {
    let frame = &data("two.pcap")[40..87];
    let mut bytes = section(ByteOrder::Little, frame);
    bytes.extend(section(ByteOrder::Big, frame));
    let capture = PcapngCapture::read(&bytes).unwrap();
    let orders: Vec<_> = capture.sections.iter().map(|s| s.byte_order).collect();
    assert_eq!(orders, [ByteOrder::Little, ByteOrder::Big]);
    assert_eq!(
        capture.sections[1].blocks[1].data.as_ref().map(|d| d.len()),
        Some(47)
    );

    let tree = capture.to_tree(&bytes, &DissectorTable::new()).unwrap();
    check_frames(&tree, bytes.len());
    let sections = &tree.node(tree.body().unwrap()).children;
    assert_eq!(text(&tree, sections[0], "byte_order"), Some("little"));
    assert_eq!(text(&tree, sections[1], "byte_order"), Some("big"));

    let mut broken = bytes.clone();
    broken[bytes.len() - 1] ^= 1;
    assert!(
        PcapngCapture::read(&broken).is_err(),
        "the two lengths must agree"
    );
}

#[test]
fn snoop_is_big_endian_by_definition() {
    let bytes = data("two.snoop");
    assert_eq!(FileFormat::of_magic(&bytes), Some(FileFormat::Snoop));
    let capture = SnoopCapture::read(&bytes).unwrap();
    assert_eq!(
        (capture.version, capture.datalink),
        (2, SnoopDatalink::ETHERNET)
    );
    let pcap = PcapCapture::read(&data("two.pcap")).unwrap();
    for (snoop, pcap) in capture.records.iter().zip(&pcap.records) {
        assert_eq!(
            (snoop.seconds, snoop.microseconds),
            (pcap.seconds, pcap.fraction)
        );
        assert_eq!(snoop.included, pcap.captured);
    }
    let tree = capture.to_tree(&bytes, &DissectorTable::new()).unwrap();
    assert_eq!(
        text(&tree, tree.body().unwrap(), "byte_order"),
        None,
        "fixed by the grammar"
    );
    check_frames(&tree, bytes.len());
}

#[test]
fn any_capture_is_read_by_its_signature() {
    let table = DissectorTable::new();
    for name in [
        "two.pcap",
        "two-be.pcap",
        "two-ns.pcap",
        "two.pcapng",
        "two.snoop",
    ] {
        let bytes = data(name);
        let tree = read_capture(&bytes, &table).unwrap_or_else(|error| panic!("{name}: {error}"));
        check_frames(&tree, bytes.len());
    }
    assert!(read_capture(b"GGUF\x03\0\0\0", &table).is_err());
}

#[test]
fn a_capture_refuses_bytes_it_was_not_read_from() {
    let bytes = data("two.pcap");
    let table = DissectorTable::new();
    let pcap = PcapCapture::read(&bytes).unwrap();
    assert!(pcap.to_tree(&bytes[..24], &table).is_err());
    let bytes = data("two.pcapng");
    let pcapng = PcapngCapture::read(&bytes).unwrap();
    assert!(pcapng.to_tree(&bytes[..40], &table).is_err());
    let bytes = data("two.snoop");
    let snoop = SnoopCapture::read(&bytes).unwrap();
    assert!(snoop.to_tree(&bytes[..16], &table).is_err());

    // Bytes of the same length that are another capture are refused too.
    let bytes = data("two.pcap");
    let mut other = bytes.clone();
    other[24 + 8] ^= 1;
    assert!(pcap.to_tree(&other, &table).is_err());
}

#[test]
fn pcapng_name_resolution_and_secrets_keep_their_options() {
    // Written by hand and read back with tshark: `-z hosts` lists both names.
    let bytes = data("meta.pcapng");
    let capture = PcapngCapture::read(&bytes).unwrap();
    let tree = capture.to_tree(&bytes, &DissectorTable::new()).unwrap();
    tree.check().unwrap();
    assert_eq!(uncovered(&tree, bytes.len() as u64), vec![]);
    let block = |name: &str| {
        all(&tree, WireNode::Unit)
            .into_iter()
            .find(|&id| text(&tree, id, "block") == Some(name))
            .unwrap_or_else(|| panic!("a {name} block"))
    };
    let comment = |unit: NodeId| {
        tree.subtree_ids(unit)
            .into_iter()
            .find(|&id| {
                kind(&tree, id) == Some(WireNode::Option)
                    && tree.node(id).attribute("kind") == Some(&AttributeValue::Integer(1))
            })
            .and_then(|option| field(&tree, option, "value"))
    };

    let names = block("name_resolution");
    assert_eq!(
        field(&tree, names, "address"),
        Some(AttributeValue::Text("192.0.2.1".to_string()))
    );
    assert_eq!(
        field(&tree, names, "name"),
        Some(AttributeValue::Text("host.test".to_string()))
    );
    let addresses: Vec<_> = tree
        .subtree_ids(names)
        .into_iter()
        .filter(|&id| text(&tree, id, "name") == Some("address"))
        .filter_map(|id| text(&tree, id, "value"))
        .collect();
    assert_eq!(addresses, ["192.0.2.1", "2001:db8::1"]);
    assert_eq!(
        comment(names),
        Some(AttributeValue::Text("names".to_string()))
    );

    let secrets = block("decryption_secrets");
    assert_eq!(
        field(&tree, secrets, "secrets"),
        Some(AttributeValue::Text("CLIENT_RANDOM 00 11\n".to_string()))
    );
    assert_eq!(
        comment(secrets),
        Some(AttributeValue::Text("imported keys".to_string()))
    );
}

#[test]
fn an_undecoded_loopback_frame_still_says_it_is_big_endian() {
    for (name, tree) in [
        ("loop.pcap", {
            let bytes = data("loop.pcap");
            PcapCapture::read(&bytes)
                .unwrap()
                .to_tree(&bytes, &DissectorTable::new())
                .unwrap()
        }),
        ("meta.pcapng", {
            let bytes = data("meta.pcapng");
            PcapngCapture::read(&bytes)
                .unwrap()
                .to_tree(&bytes, &DissectorTable::new())
                .unwrap()
        }),
    ] {
        let frame = all(&tree, WireNode::Payload)
            .into_iter()
            .find(|&id| text(&tree, id, "language") == Some("code:bsd-loopback"))
            .unwrap_or_else(|| panic!("{name}: a loopback frame"));
        assert_eq!(text(&tree, frame, "reason"), Some("undecoded"), "{name}");
        assert_eq!(
            tree.byte_order_of(frame).unwrap(),
            Some(ByteOrder::Big),
            "{name}"
        );
        let packet = all(&tree, WireNode::Packet)[0];
        assert_eq!(text(&tree, packet, "byte_order"), None, "{name}");
    }
}
