//! Messages built with scapy and checked against `tshark -V`.

use crate::test_support::{fact, int, option_kinds, read, stack, text, txt, value};
use uast_core::{AttributeValue, Tree, WireNode};

/// Every field named `name`, in order.
fn values(tree: &Tree, name: &str) -> Vec<AttributeValue> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| {
            WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Field)
                && text(tree, id, "name") == Some(name)
        })
        .filter_map(|id| tree.node(id).attribute("value").cloned())
        .collect()
}

/// The names of the messages, in order.
fn messages(tree: &Tree) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Message))
        .filter_map(|id| text(tree, id, "name").map(str::to_string))
        .collect()
}

fn yes() -> Option<AttributeValue> {
    Some(AttributeValue::Flag(true))
}

const BGP: &str = "00005e00530200005e0053010800450000ab000100004006f648c0000201c000
    02029c4000b3000000010000000150182000b0440000ffffffffffffffffffffffffffffffff
    002d01045ba0005ac000020110020601040001000102064104fa56ea01ffffffffffffffffff
    ffffffffffffff004302000000264001010040020a0202fa56ea010000fde9400304c0000201
    80040400000064c00804fde9006418c63364080affffffffffffffffffffffffffffffff0013
    04";

#[test]
fn bgp_open_update_and_keepalive_in_one_segment() {
    let (tree, _) = read("ethernet", BGP);
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "bgp"]);
    assert_eq!(messages(&tree), ["open", "update", "keepalive"]);
    assert_eq!(values(&tree, "my_autonomous_system"), [int(23456)]);
    assert_eq!(values(&tree, "bgp_identifier"), [txt("192.0.2.1")]);
    assert_eq!(values(&tree, "capability_code"), [int(1), int(65)]);
    // The four-byte AS capability, then the path's two four-byte numbers.
    assert_eq!(
        values(&tree, "autonomous_system"),
        [int(4_200_000_001), int(4_200_000_001), int(65001)]
    );
    assert_eq!(values(&tree, "origin"), [int(0)]);
    assert_eq!(values(&tree, "next_hop"), [txt("192.0.2.1")]);
    assert_eq!(values(&tree, "multi_exit_disc"), [int(100)]);
    assert_eq!(values(&tree, "community"), [txt("65001:100")]);
    assert_eq!(
        values(&tree, "prefix"),
        [txt("198.51.100.0/24"), txt("10.0.0.0/8")]
    );
    assert_eq!(
        values(&tree, "extended_length"),
        vec![AttributeValue::Flag(false); 5]
    );
}

#[test]
fn a_bgp_path_of_two_byte_numbers_and_a_cut_message() {
    // An UPDATE whose AS_PATH holds 65001 65002 as two-byte numbers, then a
    // message the bytes end inside.
    let (tree, _) = read(
        "bgp",
        "ffffffffffffffffffffffffffffffff002002000000094002060202fde9fdea
         ffffffffffffffffffffffffffffffff001704ab",
    );
    assert_eq!(messages(&tree), ["update", "keepalive"]);
    let fragment = tree.pre_order_ids().into_iter().any(|id| {
        WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Payload)
            && text(&tree, id, "reason") == Some("fragment")
    });
    assert!(fragment);
    assert_eq!(values(&tree, "autonomous_system"), [int(65001), int(65002)]);
}

#[test]
fn an_ospf_hello_with_its_checksum() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000044000100000159175ac0000201e0000005020100
         300101010100000000349300000000000000000000ffffff00000a020100000028c00002
         010000000002020202",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "ospf"]);
    assert_eq!(fact(&tree, "ospf", "checksum_valid"), yes());
    assert_eq!(value(&tree, "ospf", "router_id"), txt("1.1.1.1"));
    assert_eq!(value(&tree, "ospf", "network_mask"), txt("255.255.255.0"));
    assert_eq!(value(&tree, "ospf", "hello_interval"), int(10));
    assert_eq!(value(&tree, "ospf", "router_dead_interval"), int(40));
    assert_eq!(value(&tree, "ospf", "designated_router"), txt("192.0.2.1"));
    assert_eq!(value(&tree, "ospf", "neighbor"), txt("2.2.2.2"));
}

#[test]
fn an_ospf_update_with_router_and_network_advertisements() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000080000100000159171ec0000201e00000050204006c
         01010101000000003352000000000000000000000000000200010001010101010101010180
         000001514b003000000002c0000200ffffff000300000a02020202c00002010100000a0001
         0002c000020101010101800000011e6a0020ffffff000101010102020202",
    );
    assert_eq!(fact(&tree, "ospf", "checksum_valid"), yes());
    assert_eq!(option_kinds(&tree, "ospf"), [1, 2]);
    assert_eq!(values(&tree, "number_of_links"), [int(2)]);
    assert_eq!(values(&tree, "link_id"), [txt("192.0.2.0"), txt("2.2.2.2")]);
    assert_eq!(values(&tree, "link_type"), [int(3), int(1)]);
    assert_eq!(
        values(&tree, "attached_router"),
        [txt("1.1.1.1"), txt("2.2.2.2")]
    );
    assert_eq!(
        values(&tree, "ls_sequence_number"),
        vec![int(0x8000_0001); 2]
    );
}

#[test]
fn an_ospfv3_hello_over_ipv6() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530186dd6000000000285901fe8000000000000000000000000000
         01ff020000000000000000000000000005030100280101010100000000f58c0000000000
         0501000000000a0028010101010000000002020202",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv6", "ospf"]);
    assert_eq!(fact(&tree, "ospf", "checksum_valid"), yes());
    assert_eq!(value(&tree, "ospf", "interface_id"), int(5));
    assert_eq!(value(&tree, "ospf", "router_dead_interval"), int(40));
    assert_eq!(value(&tree, "ospf", "neighbor"), txt("2.2.2.2"));
}

#[test]
fn an_isis_lan_hello_under_llc() {
    let (tree, _) = read(
        "ethernet",
        "0180c200001400005e0053010036fefe03831b01000f01000001192168001001001e003340
         192168001001010104034900018102cc8e8404c0000201060600005e005302",
    );
    assert_eq!(stack(&tree), ["ethernet", "llc", "isis"]);
    assert_eq!(value(&tree, "isis", "type"), int(15));
    assert_eq!(value(&tree, "isis", "source_id"), txt("1921.6800.1001"));
    assert_eq!(value(&tree, "isis", "lan_id"), txt("1921.6800.1001.01"));
    assert_eq!(value(&tree, "isis", "holding_time"), int(30));
    assert_eq!(value(&tree, "isis", "pdu_length"), int(51));
    assert_eq!(option_kinds(&tree, "isis"), [1, 129, 132, 6]);
    assert_eq!(value(&tree, "isis", "address"), txt("490001"));
    assert_eq!(values(&tree, "nlpid"), [int(0xCC), int(0x8E)]);
    assert_eq!(values(&tree, "ip_address"), [txt("192.0.2.1")]);
    assert_eq!(values(&tree, "neighbor"), [txt("00:00:5e:00:53:02")]);
}

#[test]
fn vrrp_versions_two_and_three() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500002c00010000ff70194dc0000201e0000012210764
         020001f4f8c00002fec00002fd0000000000000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "vrrp"]);
    assert_eq!(fact(&tree, "vrrp", "checksum_valid"), yes());
    assert_eq!(value(&tree, "vrrp", "virtual_router_id"), int(7));
    assert_eq!(value(&tree, "vrrp", "priority"), int(100));
    assert_eq!(
        values(&tree, "ip_address"),
        [txt("192.0.2.254"), txt("192.0.2.253")]
    );

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530186dd60000000001870fffe8000000000000000000000000000
         01ff0200000000000000000000000000123107640100643eba20010db800000000000000
         0000000001",
    );
    assert_eq!(fact(&tree, "vrrp", "checksum_valid"), yes());
    assert_eq!(value(&tree, "vrrp", "max_advertisement_interval"), int(100));
    assert_eq!(values(&tree, "ip_address"), [txt("2001:db8::1")]);
}

#[test]
fn pim_hello_join_prune_and_register() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500002e000100000167175ac0000201e000000d200076b7
         00010002006900130004000000010014000412345678",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "pim"]);
    assert_eq!(fact(&tree, "pim", "checksum_valid"), yes());
    assert_eq!(option_kinds(&tree, "pim"), [1, 19, 20]);
    assert_eq!(values(&tree, "holdtime"), [int(105)]);
    assert_eq!(values(&tree, "generation_id"), [int(0x1234_5678)]);

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500003e000100000167174ac0000201e000000d230004bf
         0100c0000202000100d201000020ef01010100010001010005200a010101010005200a020202",
    );
    assert_eq!(fact(&tree, "pim", "checksum_valid"), yes());
    assert_eq!(value(&tree, "pim", "holdtime"), int(210));
    assert_eq!(
        values(&tree, "address"),
        [
            txt("192.0.2.2"),
            txt("239.1.1.1"),
            txt("10.1.1.1"),
            txt("10.2.2.2")
        ]
    );
    assert_eq!(values(&tree, "sparse"), [int(1), int(1)]);

    // A Register carries the multicast packet, read as IP; its checksum
    // covers only the first eight bytes.
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500003a000100004067f651c0000201c00002092100deff
         000000004500001e000100001011afca0a010101ef01010113881389000a755b6869",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "pim", "ipv4", "udp", "?(unknown)"]
    );
    assert_eq!(fact(&tree, "pim", "checksum_valid"), yes());
}

#[test]
fn default_routes_keep_their_prefix_and_vpn_withdrawals_stay_bytes() {
    // Withdrawn 0.0.0.0/0, an MP_UNREACH_NLRI for VPNv4 (SAFI 128), and
    // 0.0.0.0/0 announced.
    let (tree, _) = read(
        "bgp",
        "ffffffffffffffffffffffffffffffff00270200010000
         0e800f0b0001805800001100000001 00",
    );
    assert_eq!(messages(&tree), ["update"]);
    assert_eq!(
        values(&tree, "prefix"),
        [txt("0.0.0.0/0"), txt("0.0.0.0/0")]
    );
    assert_eq!(values(&tree, "withdrawn_route"), [txt("5800001100000001")]);
}

#[test]
fn an_external_lsa_with_a_further_tos() {
    let (tree, _) = read(
        "ospf",
        "0204004c010101010000000000000000000000000000000000000001
         0001020 5c633640001010101800000010000 0030
         ffffff00 80000014 00000000 00000000 8800000a0000000000000000",
    );
    assert_eq!(option_kinds(&tree, "ospf"), [5]);
    assert_eq!(value(&tree, "ospf", "metric"), int(20));
    assert_eq!(value(&tree, "ospf", "external_type_2"), int(1));
    assert_eq!(values(&tree, "tos"), [int(8)]);
    assert_eq!(values(&tree, "metric"), [int(20), int(10)]);
}
