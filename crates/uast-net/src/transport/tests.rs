//! Segments built with scapy and checked against `tshark -V`, checksums
//! included (UDP-Lite's, which Wireshark leaves unverified, against an
//! independent sum).

use crate::test_support::{fact, int, option_kinds, read, stack, value};
use uast_core::AttributeValue;

fn yes() -> Option<AttributeValue> {
    Some(AttributeValue::Flag(true))
}

#[test]
fn a_syn_with_every_common_option() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500003c0001000040068e7fc000
         0201c6336407c0000050000003e800000000a002faf06c6100000204
         05b40402080a000030390000000001030307",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp"]);
    assert_eq!(value(&tree, "tcp", "source_port"), int(49152));
    assert_eq!(value(&tree, "tcp", "sequence"), int(1000));
    assert_eq!(value(&tree, "tcp", "data_offset"), int(10));
    assert_eq!(value(&tree, "tcp", "syn"), int(1));
    assert_eq!(value(&tree, "tcp", "ack"), int(0));
    assert_eq!(value(&tree, "tcp", "window"), int(64240));
    assert_eq!(fact(&tree, "tcp", "checksum_valid"), yes());
    // MSS, SACK permitted, timestamps, no-operation, window scale.
    assert_eq!(option_kinds(&tree, "tcp"), [2, 4, 8, 1, 3]);
    assert_eq!(value(&tree, "tcp", "mss"), int(1460));
    assert_eq!(value(&tree, "tcp", "value"), int(12345));
    assert_eq!(value(&tree, "tcp", "shift"), int(7));
}

#[test]
fn data_goes_to_the_port_and_sack_lists_its_blocks() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000430002000040068e77c000
         0201c6336407c0000050000003e900001389501801f6ad0700004745
         54202f20485454502f312e310d0a486f73743a20610d0a0d0a",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "http(undecoded)"]);
    assert_eq!(value(&tree, "tcp", "psh"), int(1));
    assert_eq!(value(&tree, "tcp", "acknowledgment"), int(5001));
    assert_eq!(fact(&tree, "tcp", "checksum_valid"), yes());

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500003c0003000040068e7dc000
         0201c63364070050c00000001389000003e9a01020003efe00000101
         0512000007d000000bb800000fa000001388",
    );
    assert_eq!(option_kinds(&tree, "tcp"), [1, 1, 5]);
    assert_eq!(value(&tree, "tcp", "left_edge"), int(2000));
    assert_eq!(value(&tree, "tcp", "right_edge"), int(3000));
    assert_eq!(fact(&tree, "tcp", "checksum_valid"), yes());
}

#[test]
fn udp_over_both_ips_and_without_a_checksum() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500002f0004000040118e7ec000
         0201c633640714e90035001be7c71234010000010000000000000161
         0000010001",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "dns(undecoded)"]);
    assert_eq!(value(&tree, "udp", "length"), int(27));
    assert_eq!(fact(&tree, "udp", "checksum_valid"), yes());

    // A zero checksum over IPv4 was never computed; the frame's padding
    // belongs to IP, not UDP.
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000260005000040118e86c000
         0201c633640703e800090012000064697363617264206d6500000000
         00000000",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "udp", "discard(undecoded)"]
    );
    assert_eq!(fact(&tree, "udp", "checksum_valid"), None);

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c86dd60000000000c114020010db80000
         0000000000000000000120010db80000000000000000000000020222
         0223000c9f1b01000001",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv6", "udp", "dhcpv6(undecoded)"]
    );
    assert_eq!(fact(&tree, "udp", "checksum_valid"), yes());
}

#[test]
fn udp_lite_covers_only_its_header() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000220006000040888e12c000
         0201c6336407138817700008e82c6c69746521210000000000000000
         00000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp-lite", "?(unknown)"]);
    assert_eq!(value(&tree, "udp-lite", "checksum_coverage"), int(8));
    assert_eq!(fact(&tree, "udp-lite", "checksum_valid"), yes());
}

#[test]
fn sctp_checksums_little_endian_and_lists_chunks() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500003c0007000040848dfbc000
         0201c633640713881e610000000012ba45fe0100001c112233440001
         a000000affff0000000100050008c0000201",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "sctp"]);
    assert_eq!(fact(&tree, "sctp", "checksum_valid"), yes());
    // The CRC's bytes are written least significant first.
    assert_eq!(value(&tree, "sctp", "checksum"), int(0xfe45_ba12));
    assert_eq!(option_kinds(&tree, "sctp"), [1]);
    assert_eq!(value(&tree, "sctp", "initiate_tag"), int(0x1122_3344));
    assert_eq!(value(&tree, "sctp", "inbound_streams"), int(65535));

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500004c0008000040848deac000
         0201c633640713881e6111223344bef8db6903000014000000070001
         a0000001000000020003000300150000000800010002000000036d33
         756121000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "sctp", "?(unknown)"]);
    assert_eq!(fact(&tree, "sctp", "checksum_valid"), yes());
    assert_eq!(option_kinds(&tree, "sctp"), [3, 0]);
    assert_eq!(value(&tree, "sctp", "gap_start"), int(2));
    assert_eq!(value(&tree, "sctp", "tsn"), int(8));
    assert_eq!(value(&tree, "sctp", "payload_protocol"), int(3));
    assert_eq!(value(&tree, "sctp", "padding"), int(0));
}

#[test]
fn a_dccp_request_with_long_sequence_numbers() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000280009000040218e70c000
         0201c63364070fa0138905003cc20100000102030405544553540000
         00000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "dccp"]);
    assert_eq!(value(&tree, "dccp", "type"), int(0));
    assert_eq!(value(&tree, "dccp", "extended_sequence"), int(1));
    assert_eq!(value(&tree, "dccp", "sequence"), int(4_328_719_365));
    assert_eq!(value(&tree, "dccp", "service_code"), int(0x5445_5354));
    assert_eq!(fact(&tree, "dccp", "checksum_valid"), yes());
}

#[test]
fn obsolete_spx_over_ipx() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c8137ffff002a000500000001001b213a
         4f5d0a0000000001001b213a4f5c1234800012345678000000000003
         00000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipx", "spx"]);
    assert_eq!(value(&tree, "spx", "system_packet"), int(1));
    assert_eq!(value(&tree, "spx", "source_connection"), int(0x1234));
    assert_eq!(value(&tree, "spx", "allocation"), int(3));
    assert_eq!(value(&tree, "ipx", "padding"), int(0));
}

#[test]
fn a_segment_behind_an_authentication_header_still_checks_its_sum() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c86dd60000000002c334020010db8000000
         00000000000000000120010db800000000000000000000000206040000
         000001000000000100000000000000000000000004d200500000000000
         000000500220002f4c0000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv6", "ah", "tcp"]);
    assert_eq!(fact(&tree, "tcp", "checksum_valid"), yes());
}

#[test]
fn a_routed_ipv6_segment_sums_over_its_last_destination() {
    // Type 0, then a segment routing header, each ending at 2001:db8::99.
    for hex in [
        "001b213a4f5d001b213a4f5c86dd60000000002c2b4020010db8000000
         00000000000000000120010db800000000000000000000000206020001
         0000000020010db800000000000000000000009904d200500000000000
         000000500220002eb50000",
        "001b213a4f5d001b213a4f5c86dd60000000003c2b4020010db8000000
         00000000000000000120010db800000000000000000000000206040401
         0100000020010db800000000000000000000009920010db800000000
         000000000000000204d200500000000000000000500220002eb50000",
    ] {
        let (tree, _) = read("ethernet", hex);
        assert_eq!(stack(&tree), ["ethernet", "ipv6", "tcp"]);
        assert_eq!(fact(&tree, "tcp", "checksum_valid"), yes());
    }
}

#[test]
fn a_jumbo_udp_datagram_takes_its_length_from_ipv6() {
    let header = "001b213a4f5d001b213a4f5c86dd600000000000004020010db8000000
                  00000000000000000120010db80000000000000000000000021100c204
                  0001118004d2270f0000671f"
        .split_whitespace()
        .collect::<String>();
    let hex = format!("{header}{}", "00".repeat(70_000));
    let (tree, _) = read("ethernet", &hex);
    assert_eq!(&stack(&tree)[..3], ["ethernet", "ipv6", "udp"]);
    assert_eq!(value(&tree, "udp", "length"), int(0));
    assert_eq!(fact(&tree, "udp", "checksum_valid"), yes());
}

#[test]
fn a_cut_sctp_packet_gets_no_checksum_verdict() {
    // The second packet above, missing the last three bytes of padding.
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500004c0008000040848deac000
         0201c633640713881e6111223344bef8db6903000014000000070001
         a0000001000000020003000300150000000800010002000000036d33
         756121",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "sctp", "?(unknown)"]);
    assert_eq!(fact(&tree, "sctp", "checksum_valid"), None);
}

#[test]
fn udp_lite_coverage_past_the_datagram_is_refused() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000220006000040888e12c000
         0201c6336407138817700014e82c6c69746521210000000000000000
         00000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp-lite(malformed)"]);
}

#[test]
fn a_tunneled_segment_with_an_unknown_route_is_not_summed_over_the_tunnel() {
    // IPv6 in IPv6; the inner packet's routing header is RPL's (type 3).
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c86dd600000000054294020010db8000100
         00000000000000000120010db800010000000000000000000260000000
         002c2b4020010db800020000000000000000000120010db80002000000
         00000000000002060203010000000020010db800020000000000000000
         009904d200500000000000000000500220002eb10000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv6", "ipv6", "tcp"]);
    assert_eq!(fact(&tree, "tcp", "checksum_valid"), None);
}
