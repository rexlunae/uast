//! Frames checked field by field against what Wireshark's dissectors say of
//! the same bytes (`tshark -V`).

use crate::{DissectorTable, uncovered};
use uast_core::{AttributeValue, NodeId, Tree, WireNode};

fn bytes(hex: &str) -> Vec<u8> {
    let digits: String = hex.split_whitespace().collect();
    (0..digits.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).expect("hex"))
        .collect()
}

/// Reads a frame as `protocol` with every reader, and checks the tree holds.
fn read(protocol: &str, hex: &str) -> (Tree, Vec<u8>) {
    let frame = bytes(hex);
    let tree = DissectorTable::standard()
        .dissect(&protocol.parse().expect("a grammar"), &frame)
        .expect("reads");
    tree.check().expect("well-formed");
    assert_eq!(
        uncovered(&tree, frame.len() as u64),
        vec![],
        "every byte is placed"
    );
    (tree, frame)
}

fn text<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t str> {
    tree.node(id)
        .attribute(key)
        .and_then(AttributeValue::as_text)
}

/// The languages of the units and payloads, outermost first.
fn stack(tree: &Tree) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| {
            matches!(
                WireNode::from_type(tree.node(id).node_type),
                Some(WireNode::Unit | WireNode::Payload)
            )
        })
        .map(|id| {
            let language = text(tree, id, "language")
                .unwrap_or("?")
                .trim_start_matches("code:");
            match text(tree, id, "reason") {
                Some(reason) => format!("{language}({reason})"),
                None => language.to_string(),
            }
        })
        .collect()
}

/// A field's value, found by name within the unit of `protocol`.
fn value(tree: &Tree, protocol: &str, name: &str) -> AttributeValue {
    let unit = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| {
            WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Unit)
                && text(tree, id, "language") == Some(&format!("code:{protocol}"))
        })
        .unwrap_or_else(|| panic!("no {protocol} unit"));
    let mut ids = vec![unit];
    while let Some(id) = ids.pop() {
        let node = tree.node(id);
        if WireNode::from_type(node.node_type) == Some(WireNode::Field)
            && text(tree, id, "name") == Some(name)
        {
            return node.attribute("value").cloned().expect("a value");
        }
        // Stay inside this unit: nested units have their own fields.
        for &child in node.children.iter().rev() {
            if id == unit || WireNode::from_type(tree.node(child).node_type) != Some(WireNode::Unit)
            {
                ids.push(child);
            }
        }
    }
    panic!("no {name} in {protocol}")
}

fn int(value: i64) -> AttributeValue {
    AttributeValue::Integer(value)
}

fn txt(value: &str) -> AttributeValue {
    AttributeValue::Text(value.to_string())
}

#[test]
fn ethernet_vlan_and_arp_with_padding() {
    let (tree, _) = read(
        "ethernet",
        "ffffffffffff 001b213a4f5c 8100 6064 0806
         0001 0800 06 04 0001 001b213a4f5c c0a80001 000000000000 c0a800c7
         0000 0000 0000 0000 0000 0000 0000 0000 0000",
    );
    assert_eq!(stack(&tree), ["ethernet", "vlan", "arp"]);
    assert_eq!(value(&tree, "vlan", "priority"), int(3));
    assert_eq!(value(&tree, "vlan", "vlan_id"), int(100));
    assert_eq!(value(&tree, "arp", "operation"), int(1));
    assert_eq!(value(&tree, "arp", "sender_protocol"), txt("192.168.0.1"));
    assert_eq!(value(&tree, "arp", "target_protocol"), txt("192.168.0.199"));
    assert_eq!(value(&tree, "arp", "padding"), int(0));
}

#[test]
fn ieee_802_3_llc_and_rapid_spanning_tree() {
    // tshark: RSTP, flags 0x3c (forwarding, learning, designated), root path cost 4.
    let (tree, _) = read(
        "ethernet",
        "0180c2000000 001b213a4f5c 0026 42 42 03
         0000 02 02 3c 8000001b213a4f5c 00000004 8000001b213a4f5d 8001
         0000 1400 0200 0f00 00 0000000000000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "llc", "stp"]);
    assert_eq!(value(&tree, "ethernet", "length"), int(38));
    assert_eq!(value(&tree, "ethernet", "padding"), int(0));
    assert_eq!(value(&tree, "llc", "control"), int(3));
    assert_eq!(value(&tree, "stp", "version"), int(2));
    assert_eq!(value(&tree, "stp", "forwarding"), int(1));
    assert_eq!(value(&tree, "stp", "learning"), int(1));
    assert_eq!(value(&tree, "stp", "port_role"), int(3));
    assert_eq!(value(&tree, "stp", "topology_change"), int(0));
    assert_eq!(value(&tree, "stp", "root_path_cost"), int(4));
    assert_eq!(value(&tree, "stp", "hello_time"), int(0x0200));
}

#[test]
fn snap_carries_an_ether_type_and_novell_raw_carries_ipx() {
    let (tree, _) = read(
        "ethernet",
        "ffffffffffff 001b213a4f5c 000c aa aa 03 000000 0800 4500 0014 0001",
    );
    assert_eq!(stack(&tree), ["ethernet", "llc", "snap", "ipv4(undecoded)"]);

    let (tree, _) = read("ethernet", "ffffffffffff 001b213a4f5c 0004 ffff 001e");
    assert_eq!(stack(&tree), ["ethernet", "ipx(undecoded)"]);
}

#[test]
fn lldp_tlvs_with_text_where_the_standard_says_text() {
    let (tree, _) = read(
        "ethernet",
        "0180c200000e 001b213a4f5c 88cc
         0207 04001b213a4f5c 0403 053131 0602 0078 0a05 7377697463 0000",
    );
    assert_eq!(stack(&tree), ["ethernet", "lldp"]);
    let options: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Option))
        .map(|id| tree.node(id).attribute("kind").cloned().unwrap())
        .collect();
    assert_eq!(options, [int(1), int(2), int(3), int(5), int(0)]);
    assert_eq!(value(&tree, "lldp", "value"), txt("04001b213a4f5c"));
    let names: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| text(&tree, id, "name") == Some("value"))
        .map(|id| tree.node(id).attribute("value").cloned().unwrap())
        .collect();
    assert!(names.contains(&txt("switc")), "{names:?}");
}

#[test]
fn pppoe_session_and_discovery() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d 001b213a4f5c 8864 11 00 1234 000c 0021 45000014000100004006",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "pppoe", "ppp", "ipv4(undecoded)"]
    );
    assert_eq!(value(&tree, "pppoe", "session_id"), int(0x1234));
    // A PPP payload inside PPPoE has no address or control bytes.
    assert_eq!(value(&tree, "ppp", "protocol"), int(0x21));

    let (tree, _) = read(
        "ethernet",
        "ffffffffffff 001b213a4f5c 8863 11 09 0000 000c 0101 0004 74657374 0103 0000",
    );
    assert_eq!(stack(&tree), ["ethernet", "pppoe"]);
    assert_eq!(value(&tree, "pppoe", "code"), int(9));
    let service = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| text(&tree, id, "value") == Some("test"));
    assert!(service.is_some(), "the service name tag is text");
}

#[test]
fn linux_cooked_captures_of_both_versions() {
    let ip = "4500 0014 0001 0000 4006 0000 c0a80001 c0a800c7";
    let (tree, _) = read(
        "sll@1",
        &format!("0000 0001 0006 001b213a4f5c0000 0800 {ip}"),
    );
    assert_eq!(stack(&tree), ["sll@1", "ipv4(undecoded)"]);
    assert_eq!(value(&tree, "sll@1", "address"), txt("00:1b:21:3a:4f:5c"));

    let (tree, _) = read(
        "sll@2",
        &format!("0800 0000 00000002 0001 00 06 001b213a4f5c0000 {ip}"),
    );
    assert_eq!(stack(&tree), ["sll@2", "ipv4(undecoded)"]);
    assert_eq!(value(&tree, "sll@2", "interface_index"), int(2));

    // Version 2 carrying an 802.2 frame begins with protocol 4, which the
    // header alone would read as a version 1 packet type: the link type decides.
    let (tree, _) = read(
        "sll@2",
        "0004 0000 00000002 0001 00 06 001b213a4f5c0000 aaaa03",
    );
    assert_eq!(stack(&tree)[..2], ["sll@2", "llc"]);
}

#[test]
fn bsd_loopback_reads_its_family_in_the_capture_order() {
    use crate::PcapCapture;
    let ip = bytes("4500 0014 0001 0000 4006 0000 c0a80001 c0a800c7");
    for (little, family) in [(true, 2u32.to_le_bytes()), (false, 2u32.to_be_bytes())] {
        let mut file = Vec::new();
        let u32b = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let u16b = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        file.extend(u32b(0xA1B2_C3D4));
        file.extend(u16b(2));
        file.extend(u16b(4));
        file.extend([0; 8]);
        file.extend(u32b(65535));
        file.extend(u32b(0));
        file.extend([0; 8]);
        file.extend(u32b(24));
        file.extend(u32b(24));
        file.extend(family);
        file.extend(&ip);
        let tree = PcapCapture::read(&file)
            .unwrap()
            .to_tree(&file, &DissectorTable::standard())
            .unwrap();
        assert_eq!(stack(&tree), ["bsd-loopback", "ipv4(undecoded)"]);
        assert_eq!(value(&tree, "bsd-loopback", "family"), int(2));
    }
}

#[test]
fn an_mpls_label_stack_ends_at_its_bottom() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d 001b213a4f5c 8847 00064 0 40 00065 1 3f 4500 0014",
    );
    assert_eq!(stack(&tree), ["ethernet", "mpls", "ipv4(undecoded)"]);
    let labels: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| text(&tree, id, "name") == Some("label"))
        .map(|id| tree.node(id).attribute("value").cloned().unwrap())
        .collect();
    assert_eq!(labels, [int(100), int(101)]);
}

#[test]
fn wlan_is_little_endian_and_protected_frames_are_encrypted() {
    // tshark: QoS Data, To DS, sequence number 1.
    let frame = "8801 2c00 001b213a4f5c 001b213a4f5d 001b213a4f5e 1000 0000
                 aaaa03 000000 0800 4500 0014 0001 0000 4006 0000 c0a80001 c0a800c7";
    let (tree, _) = read("wlan", frame);
    assert_eq!(stack(&tree), ["wlan", "llc", "snap", "ipv4(undecoded)"]);
    assert_eq!(value(&tree, "wlan", "subtype"), int(8));
    assert_eq!(value(&tree, "wlan", "type"), int(2));
    assert_eq!(value(&tree, "wlan", "to_ds"), int(1));
    assert_eq!(value(&tree, "wlan", "duration"), int(44));
    assert_eq!(value(&tree, "wlan", "sequence"), int(1));
    assert_eq!(value(&tree, "wlan", "fragment"), int(0));

    let (tree, _) = read(
        "wlan",
        "8841 2c00 001b213a4f5c 001b213a4f5d 001b213a4f5e 1000 0000 deadbeef",
    );
    assert_eq!(stack(&tree), ["wlan", "?(encrypted)"]);
}

#[test]
fn token_ring_and_fddi_reach_llc() {
    let (tree, _) = read(
        "token-ring",
        "10 40 ffffffffffff 801b213a4f5c 0630 0011 0012 aaaa03 000000 0806 0001",
    );
    assert_eq!(
        stack(&tree)[..4],
        ["token-ring", "llc", "snap", "arp(truncated)"]
    );
    assert_eq!(value(&tree, "token-ring", "route"), txt("063000110012"));

    let (tree, _) = read(
        "fddi",
        "50 ffffffffffff 001b213a4f5c aaaa03 000000 0800 4500 0014",
    );
    assert_eq!(stack(&tree), ["fddi", "llc", "snap", "ipv4(undecoded)"]);
}

#[test]
fn lacp_actor_and_partner() {
    let (tree, _) = read(
        "ethernet",
        "0180c2000002 001b213a4f5c 8809 01 01
         01 14 8000 001b213a4f5c 0001 00ff 0001 3d 000000
         02 14 8000 001b213a4f5d 0001 00ff 0002 3c 000000
         00 00",
    );
    assert_eq!(stack(&tree), ["ethernet", "lacp"]);
    let kinds: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Option))
        .map(|id| tree.node(id).attribute("kind").cloned().unwrap())
        .collect();
    assert_eq!(kinds, [int(1), int(2), int(0)]);
}

#[test]
fn slip_and_ppp_hand_on_ip() {
    let ip = "4500 0014 0001 0000 4006 0000 c0a80001 c0a800c7";
    let (tree, _) = read("slip", &format!("00 {} {ip}", "00".repeat(15)));
    assert_eq!(stack(&tree), ["slip", "ipv4(undecoded)"]);
    let (tree, _) = read("ppp", &format!("ff03 0021 {ip}"));
    assert_eq!(stack(&tree), ["ppp", "ipv4(undecoded)"]);
    // A compressed protocol field is one odd byte.
    let (tree, _) = read("ppp", &format!("21 {ip}"));
    assert_eq!(stack(&tree), ["ppp", "ipv4(undecoded)"]);
}

#[test]
fn a_vlan_tag_can_carry_an_802_3_length() {
    let (tree, _) = read(
        "ethernet",
        "0180c2000000001b213a4f5c8100000a002642420300000000000000
         00000000000000000000000000000000000000000100140002000f00",
    );
    assert_eq!(stack(&tree), ["ethernet", "vlan", "llc", "stp"]);
    assert_eq!(value(&tree, "vlan", "vlan_id"), int(10));
    assert_eq!(value(&tree, "vlan", "length"), int(38));
}

#[test]
fn an_aggregate_msdu_is_not_read_as_llc() {
    let (tree, _) = read(
        "wlan",
        "88010000001122334455001b213a4f5c001122334455000080000011
         22334455001b213a4f5c0004aabbccdd",
    );
    assert_eq!(stack(&tree), ["wlan", "?(data)"]);
    assert_eq!(value(&tree, "wlan", "qos_control"), int(0x0080));
}

#[test]
fn arp_dots_only_ipv4_addresses() {
    let (tree, _) = read(
        "ethernet",
        "ffffffffffff001b213a4f5c08060001809b06040001000000000000
         0102030400000000000001020305",
    );
    assert_eq!(value(&tree, "arp", "protocol_type"), int(0x809b));
    assert_eq!(value(&tree, "arp", "sender_protocol"), txt("01020304"));
}

#[test]
fn lacp_lengths_count_their_header_and_lldp_types_are_bits() {
    let (tree, _) = read(
        "ethernet",
        "0180c2000002001b213a4f5c88090101011400000000000000000000
         00000000000000000214000000000000000000000000000000000000
         03100000000000000000000000000000000000000000000000000000
         00000000000000000000000000000000000000000000000000000000
         000000000000000000000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "lacp"]);
    // The actor TLV: 18 bytes of value, a length of 20 on the wire.
    assert_eq!(value(&tree, "lacp", "length"), int(20));

    let (tree, _) = read(
        "ethernet",
        "0180c200000e001b213a4f5c88cc020704001b213a4f5c04030531310000",
    );
    let length = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| text(&tree, id, "name") == Some("length"))
        .expect("a length");
    assert_eq!(
        tree.node(length).attribute("bit_offset"),
        Some(&AttributeValue::Integer(7))
    );
    assert_eq!(
        tree.node(length).attribute("bits"),
        Some(&AttributeValue::Integer(9))
    );
}

#[test]
fn a_pppoe_discovery_with_bytes_too_few_for_a_tag_is_malformed() {
    let frame = bytes("ffffffffffff001b213a4f5c8863110900000001ff");
    let tree = DissectorTable::standard()
        .dissect(&"ethernet".parse().expect("a grammar"), &frame)
        .expect("reads");
    assert_eq!(stack(&tree), ["ethernet", "pppoe(malformed)"]);
}
