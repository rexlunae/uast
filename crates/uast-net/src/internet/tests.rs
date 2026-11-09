//! Packets built with scapy and checked field by field against what
//! Wireshark's dissectors say of the same bytes (`tshark -V`), checksums
//! included.

use crate::test_support::{fact, int, option_kinds, read, stack, txt, units, value};
use uast_core::AttributeValue;

fn yes() -> Option<AttributeValue> {
    Some(AttributeValue::Flag(true))
}

#[test]
fn ipv4_options_and_an_echo_request() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004800002c1234000040016e59c000
         0201c6336407070704000000000100000000080018b5007700037069
         6e670000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "icmp", "?(data)"]);
    assert_eq!(value(&tree, "ipv4", "ihl"), int(8));
    assert_eq!(value(&tree, "ipv4", "total_length"), int(44));
    assert_eq!(value(&tree, "ipv4", "source"), txt("192.0.2.1"));
    assert_eq!(value(&tree, "ipv4", "padding"), int(0));
    assert_eq!(fact(&tree, "ipv4", "checksum_valid"), yes());
    // Record route, no-operation, end of list.
    assert_eq!(option_kinds(&tree, "ipv4"), [7, 1, 0]);
    assert_eq!(value(&tree, "icmp", "type"), int(8));
    assert_eq!(value(&tree, "icmp", "identifier"), int(0x77));
    assert_eq!(value(&tree, "icmp", "sequence"), int(3));
    assert_eq!(fact(&tree, "icmp", "checksum_valid"), yes());
}

#[test]
fn a_fragment_waits_for_reassembly_and_padding_stays_in_ip() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500002c0007200040116e7ec000
         0201c633640700000000000000000000000000000000000000000000
         00000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "?(fragment)"]);
    assert_eq!(value(&tree, "ipv4", "more_fragments"), int(1));
    assert_eq!(value(&tree, "ipv4", "fragment_offset"), int(0));

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500001c0008000040018e9dc000
         0201c63364070000fffd000100010000000000000000000000000000
         00000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "icmp"]);
    assert_eq!(value(&tree, "icmp", "type"), int(0));
    assert_eq!(value(&tree, "ipv4", "padding"), int(0));
}

#[test]
fn an_icmp_error_quotes_the_packet_it_is_about() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c080045000038000a000040018e7fc000
         0201c63364070303835200000000450000270009000040118e81c633
         6407c000020114e9003500136479",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "icmp", "ipv4", "udp"]);
    assert_eq!(value(&tree, "icmp", "code"), int(3));
    assert_eq!(fact(&tree, "icmp", "checksum_valid"), yes());
    let inner = units(&tree, "ipv4")[1];
    assert_eq!(tree.node(inner).attribute("checksum_valid"), yes().as_ref());
}

#[test]
fn ipv6_hop_by_hop_options_and_a_listener_report() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c86dd6000000000200001fe8000000000
         00000000000000000001ff0200000000000000000000000000163a00
         05020000010083007f1400000000ff02000000000000000000000000
         00fb",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv6", "icmpv6"]);
    assert_eq!(value(&tree, "ipv6", "next_header"), int(0));
    assert_eq!(value(&tree, "ipv6", "source"), txt("fe80::1"));
    assert_eq!(option_kinds(&tree, "ipv6"), [0]);
    assert_eq!(value(&tree, "icmpv6", "type"), int(131));
    assert_eq!(value(&tree, "icmpv6", "multicast_address"), txt("ff02::fb"));
    assert_eq!(fact(&tree, "icmpv6", "checksum_valid"), yes());
}

#[test]
fn an_ipv6_fragment_header_ends_in_a_fragment() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c86dd6000000000182c4020010db80000
         0000000000000000000120010db80000000000000000000000023b00
         000100abcdef00000000000000000000000000000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv6", "?(fragment)"]);
    assert_eq!(option_kinds(&tree, "ipv6"), [44]);
    assert_eq!(value(&tree, "ipv6", "more_fragments"), int(1));
    assert_eq!(value(&tree, "ipv6", "identification"), int(0x00ab_cdef));
}

#[test]
fn neighbor_discovery_and_its_options() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c86dd6000000000203aff20010db80000
         00000000000000000001ff0200000000000000000001ff0000028700
         ad760000000020010db80000000000000000000000020101001b213a
         4f5c",
    );
    assert_eq!(value(&tree, "icmpv6", "type"), int(135));
    assert_eq!(value(&tree, "icmpv6", "target"), txt("2001:db8::2"));
    assert_eq!(fact(&tree, "icmpv6", "checksum_valid"), yes());
    assert_eq!(option_kinds(&tree, "icmpv6"), [1]);
    assert_eq!(
        value(&tree, "icmpv6", "link_layer_address"),
        txt("00:1b:21:3a:4f:5c")
    );

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c86dd6000000000383afffe8000000000
         00000000000000000001ff0200000000000000000000000000018600
         6e5a008807080000000000000000030440c000015180000038400000
         000020010db800010000000000000000000005010000000005dc",
    );
    assert_eq!(value(&tree, "icmpv6", "managed"), int(1));
    assert_eq!(value(&tree, "icmpv6", "other"), int(0));
    assert_eq!(value(&tree, "icmpv6", "router_lifetime"), int(1800));
    assert_eq!(option_kinds(&tree, "icmpv6"), [3, 5]);
    assert_eq!(value(&tree, "icmpv6", "prefix_length"), int(64));
    assert_eq!(value(&tree, "icmpv6", "on_link"), int(1));
    assert_eq!(value(&tree, "icmpv6", "autonomous"), int(1));
    assert_eq!(value(&tree, "icmpv6", "valid_lifetime"), int(86400));
    assert_eq!(value(&tree, "icmpv6", "prefix"), txt("2001:db8:1::"));
    assert_eq!(value(&tree, "icmpv6", "mtu"), int(1500));
    assert_eq!(fact(&tree, "icmpv6", "checksum_valid"), yes());
}

#[test]
fn igmp_versions_two_and_three() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c080046c00020000100000102811ac000
         0201e00000fb9404000016000904e00000fb00000000000000000000
         00000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "igmp"]);
    assert_eq!(value(&tree, "igmp", "type"), int(0x16));
    assert_eq!(value(&tree, "igmp", "group_address"), txt("224.0.0.251"));
    assert_eq!(fact(&tree, "igmp", "checksum_valid"), yes());
    // Router alert.
    assert_eq!(option_kinds(&tree, "ipv4"), [0x94]);

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004600003000010000010282afc000
         0201e00000169404000022006fe50000000101000002e8010101c000
         0209c000020a",
    );
    assert_eq!(value(&tree, "igmp", "record_count"), int(1));
    assert_eq!(option_kinds(&tree, "igmp"), [1]);
    assert_eq!(value(&tree, "igmp", "multicast_address"), txt("232.1.1.1"));
    assert_eq!(value(&tree, "igmp", "source"), txt("192.0.2.9"));
    assert_eq!(fact(&tree, "igmp", "checksum_valid"), yes());

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004600002400010000010282d0c000
         0201e0000001940400001164ec1e00000000027d0000000000000000
         00000000",
    );
    assert_eq!(value(&tree, "igmp", "max_response_time"), int(100));
    assert_eq!(value(&tree, "igmp", "robustness"), int(2));
    assert_eq!(value(&tree, "igmp", "query_interval_code"), int(125));
    assert_eq!(value(&tree, "igmp", "source_count"), int(0));
    assert_eq!(fact(&tree, "igmp", "checksum_valid"), yes());
}

#[test]
fn gre_with_key_sequence_and_checksum_and_pptp_carrying_ppp() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c080045000040000b0000402f8e48c000
         0201c6336407b000080047d000000000002a000000054500001c000c
         0000400166d30a0000010a0000020800f7fb00020002",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "gre", "ipv4", "icmp"]);
    assert_eq!(value(&tree, "gre", "key"), int(42));
    assert_eq!(value(&tree, "gre", "sequence"), int(5));
    assert_eq!(value(&tree, "gre", "version"), int(0));
    assert_eq!(fact(&tree, "gre", "checksum_valid"), yes());

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c080045000044000d0000402f8e42c000
         0201c63364073081880b002000550000000300000002ff0300214500
         001c000e0000400166d10a0000010a0000020800f7f900030003",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "gre", "ppp", "ipv4", "icmp"]
    );
    assert_eq!(value(&tree, "gre", "version"), int(1));
    assert_eq!(value(&tree, "gre", "payload_length"), int(32));
    assert_eq!(value(&tree, "gre", "call_id"), int(0x55));
    assert_eq!(value(&tree, "gre", "acknowledgment"), int(2));
}

#[test]
fn ip_in_ip_and_ipv6_in_ipv4() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c080045000030000f000040048e7fc000
         0201c63364074500001c00100000400166cf0a0000010a0000020800
         f7f700040004",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "ipip", "ipv4", "icmp"]);

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000440011000040298e44c000
         0201c63364076000000000083a4020010db800000000000000000000
         000120010db80000000000000000000000028000243e00050005",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "ipv6", "icmpv6"]);
    assert_eq!(value(&tree, "icmpv6", "identifier"), int(5));
    // IPv6 inside IPv4: the pseudo-header is the inner packet's.
    assert_eq!(fact(&tree, "icmpv6", "checksum_valid"), yes());
}

#[test]
fn ah_authenticates_and_esp_encrypts() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000340012000040338e49c000
         0201c633640701040000000001000000000111111111111111111111
         11110800f7f300060006",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "ah", "icmp"]);
    assert_eq!(value(&tree, "ah", "spi"), int(0x100));
    assert_eq!(value(&tree, "ah", "icv"), txt("111111111111111111111111"));

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000340013000040328e49c000
         0201c63364070000020000000002aaaaaaaaaaaaaaaaaaaaaaaaaaaa
         aaaaaaaaaaaaaaaaaaaa",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "esp", "?(encrypted)"]);
    assert_eq!(value(&tree, "esp", "sequence"), int(2));
}

#[test]
fn obsolete_ipx_and_appletalk_ddp() {
    let (tree, _) = read(
        "ethernet",
        "ffffffffffff001b213a4f5c8137ffff0022000400000001ffffffff
         ffff045200000002001b213a4f5c4000000100040000000000000000
         00000000",
    );
    // Socket 0x0452 is SAP, which has no grammar here.
    assert_eq!(stack(&tree), ["ethernet", "ipx", "?(unknown)"]);
    assert_eq!(value(&tree, "ipx", "length"), int(34));
    assert_eq!(value(&tree, "ipx", "destination_network"), txt("00000001"));
    assert_eq!(value(&tree, "ipx", "source_node"), txt("00:1b:21:3a:4f:5c"));
    assert_eq!(value(&tree, "ipx", "destination_socket"), int(0x0452));
    assert_eq!(value(&tree, "ipx", "padding"), int(0));

    let (tree, _) = read(
        "ethernet",
        "090007ffffff001b213a4f5c002caaaa03080007809b002455a000ff
         0010ff0502fd022101001005fd00013d0b4c61736572577269746572
         012a0000",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "llc", "snap", "ddp", "nbp(undecoded)"]
    );
    assert_eq!(value(&tree, "ddp", "length"), int(36));
    assert_eq!(value(&tree, "ddp", "source_network"), int(16));
    assert_eq!(value(&tree, "ddp", "source_socket"), int(253));
    assert_eq!(value(&tree, "ddp", "type"), int(2));
    assert_eq!(fact(&tree, "ddp", "checksum_valid"), yes());
}

#[test]
fn refusals_and_offloaded_lengths() {
    // Version 5 is not IPv4.
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800 5500001c0008000040018e9dc0000201c6336407",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4(malformed)"]);
    // A capture cut inside the header.
    let (tree, _) = read("ethernet", "001b213a4f5d001b213a4f5c0800 4500001c00080000");
    assert_eq!(stack(&tree), ["ethernet", "ipv4(truncated)"]);
    // Segmentation offload leaves the total length zero.
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800 450000000008000040018e9dc0000201c6336407
         0000fffd00010001",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "icmp"]);
    assert_eq!(fact(&tree, "ipv4", "length_from_capture"), yes());
}

#[test]
fn a_later_ipv6_fragment_is_not_read_as_the_header_it_names() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c86dd6000000000182c4020010db80000
         0000000000000000000120010db80000000000000000000000023c00
         000800000007000102030405060708090a0b0c0d0e0f",
    );
    // Offset 1 names destination options, but its bytes are mid-packet.
    assert_eq!(stack(&tree), ["ethernet", "ipv6", "?(fragment)"]);
    assert_eq!(value(&tree, "ipv6", "fragment_offset"), int(1));
}

#[test]
fn an_ipv6_payload_length_of_zero_without_a_jumbo_option_is_empty() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c86dd6000000000003a4020010db80000
         0000000000000000000120010db80000000000000000000000020000
         00000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv6"]);
    assert_eq!(value(&tree, "ipv6", "padding"), int(0));
}

#[test]
fn enhanced_gre_bounds_its_ppp_payload() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500002800010000402ff6a2c000
         0201c00002023001880b0004000900000001ff030021aabbccdd",
    );
    assert_eq!(&stack(&tree)[..4], ["ethernet", "ipv4", "gre", "ppp"]);
    assert_eq!(value(&tree, "gre", "payload_length"), int(4));
    assert_eq!(value(&tree, "gre", "padding"), int(0));
    let ppp = units(&tree, "ppp")[0];
    assert_eq!(tree.node(ppp).span.end - tree.node(ppp).span.start, 4);
}

#[test]
fn a_short_enhanced_gre_capture_keeps_what_it_has() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500002800010000402ff6a2c000
         0201c00002023001880b000c000900000001ff030021aabbccdd",
    );
    assert_eq!(&stack(&tree)[..4], ["ethernet", "ipv4", "gre", "ppp"]);
    assert_eq!(value(&tree, "gre", "payload_length"), int(12));
    let ppp = units(&tree, "ppp")[0];
    assert_eq!(tree.node(ppp).span.end - tree.node(ppp).span.start, 8);
}
