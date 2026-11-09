//! Packets built with scapy and by hand, checked against `tshark -V`.

use crate::test_support::{
    fact, field_values, int, message_names, pairs, payload_reasons, read, stack, txt, value,
};
use uast_core::AttributeValue;

#[test]
fn vxlan_carries_an_ethernet_frame() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500004e000100004011f69ac0000201c0000202c35012b5003a
         ff47080000000012340000005e00530b00005e00530a08004500001c00010000400166de0a000001
         0a0000020800f7ff00000000",
    );
    assert_eq!(
        stack(&tree),
        [
            "ethernet", "ipv4", "udp", "vxlan", "ethernet", "ipv4", "icmp"
        ]
    );
    assert_eq!(value(&tree, "vxlan", "vni"), int(0x1234));
    assert_eq!(value(&tree, "vxlan", "vni_valid"), int(1));
}

#[test]
fn an_l2tp_control_message_reads_its_avps() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000065000100004011f683c0000201c000020206a506a50051
         4564c8020049000000000000000080080000000000018008000000020100800a0000000300000003
         8011000000076c61632e6578616d706c658008000000090007000a0000000841636d65",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "l2tp"]);
    assert_eq!(value(&tree, "l2tp", "length"), int(73));
    assert_eq!(
        message_names(&tree),
        pairs(&[("start_control_connection_request", "code:l2tp")])
    );
    assert_eq!(
        field_values(&tree, "attribute_type"),
        [0, 2, 3, 7, 9, 8].map(int)
    );
    assert_eq!(
        field_values(&tree, "value"),
        [
            int(1),
            int(0x0100),
            int(3),
            txt("lac.example"),
            int(7),
            txt("Acme")
        ]
    );

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000028000100004011f6c0c0000201c000020206a506a50014
         a65fc802000c0007000000010002",
    );
    assert_eq!(
        fact(&tree, "l2tp", "zero_length_body"),
        Some(AttributeValue::Flag(true))
    );
    assert_eq!(value(&tree, "l2tp", "nr"), int(2));
}

#[test]
fn l2tp_data_carries_ppp() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000044000100004011f6a4c0000201c000020206a506a50030
         2ee14002002800070009ff0300214500001c00010000400166de0a0000010a0000020800f7ff0000
         0000",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "udp", "l2tp", "ppp", "ipv4", "icmp"]
    );
    assert_eq!(value(&tree, "l2tp", "tunnel_id"), int(7));
    assert_eq!(value(&tree, "l2tp", "session_id"), int(9));
}

#[test]
fn l2tp_over_ip_begins_with_a_session_id() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500001c000100004073f66ac0000201c00002020000000361626364",
    );
    assert_eq!(stack(&tree)[..3], ["ethernet", "ipv4", "l2tp-ip"]);
    assert_eq!(value(&tree, "l2tp-ip", "session_id"), int(3));

    // A session id of zero: a control message follows.
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000024000100004073f662c0000201c0000202
         00000000c803000c0000000500000001",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "l2tp-ip"]);
    assert_eq!(value(&tree, "l2tp-ip", "control_connection_id"), int(5));
    assert_eq!(value(&tree, "l2tp-ip", "length"), int(12));
    assert_eq!(
        fact(&tree, "l2tp-ip", "zero_length_body"),
        Some(AttributeValue::Flag(true))
    );
}

#[test]
fn an_l2tp_length_shorter_than_its_header_is_malformed() {
    let read = crate::DissectorTable::standard().dissect(
        &"l2tp".parse().expect("a grammar"),
        &crate::test_support::bytes("c80200060007000000010002"),
    );
    assert!(matches!(read, Err(crate::NetError::Malformed(_))));
}

#[test]
fn pptp_control_messages_in_one_segment() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500016c000100004006f587c0000201c0000202c35006bb0000
         00010000000150182000b5730000009c00011a2b3c4d00010000010000000000000000000000ffff
         0100636c69656e740000000000000000000000000000000000000000000000000000000000000000
         000000000000000000000000000000000000000000000000000061636d6500000000000000000000
         00000000000000000000000000000000000000000000000000000000000000000000000000000000
         0000000000000000000000a800011a2b3c4d00070000000500000000800080000000000000030000
         00030010000000000000353535313233340000000000000000000000000000000000000000000000
         00000000000000000000000000000000000000000000000000000000000000000000000000000000
         00000000000000000000000000000000000000000000000000000000000000000000000000000000
         000000000000000000000000000000000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "pptp"]);
    assert_eq!(
        message_names(&tree),
        pairs(&[
            ("start_control_connection_request", "code:pptp"),
            ("outgoing_call_request", "code:pptp"),
        ])
    );
    assert_eq!(field_values(&tree, "host_name"), [txt("client")]);
    assert_eq!(field_values(&tree, "vendor_string"), [txt("acme")]);
    assert_eq!(field_values(&tree, "call_id"), [int(5)]);
    assert_eq!(field_values(&tree, "phone_number"), [txt("5551234")]);
    assert_eq!(field_values(&tree, "maximum_channels"), [int(0xffff)]);
}

#[test]
fn wireguard_reads_its_indices_little_endian() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e0053010800450000b0000100004011f638c0000201c0000202c350ca6c009c
         e5f00100000004030201000000000000000000000000000000000000000000000000000000000000
         00000000000000000000000000000000000000000000000000000000000000000000000000000000
         00000000000000000000000000000000000000000000000000000000000000000000000000000000
         000000000000000000000000000000000000000000000000000000000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "wireguard"]);
    assert_eq!(value(&tree, "wireguard", "message_type"), int(1));
    assert_eq!(value(&tree, "wireguard", "sender_index"), int(0x0102_0304));

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500004c000100004011f69cc0000201c0000202c350ca6c0038
         bb95040000000d0c0b0a050000000000000011111111111111111111111111111111111111111111
         11111111111111111111",
    );
    assert_eq!(
        value(&tree, "wireguard", "receiver_index"),
        int(0x0a0b_0c0d)
    );
    assert_eq!(value(&tree, "wireguard", "counter"), int(5));
    assert_eq!(payload_reasons(&tree), ["encrypted"]);
}

#[test]
fn openvpn_over_udp_and_tcp() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500002a000100004011f6bec0000201c0000202c35004aa0016
         26b23811223344556677880000000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "openvpn"]);
    assert_eq!(
        message_names(&tree),
        pairs(&[("hard_reset_client_v2", "code:openvpn")])
    );
    assert_eq!(field_values(&tree, "ack_count"), [int(0)]);

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000066000100004006f68dc0000201c0000202c35004aa0000
         000100000001501820008a0600000024201122334455667788010000000088776655443322110000
         000116030100050100000100001628112233445566778801000000018877665544332211",
    );
    assert_eq!(
        message_names(&tree),
        pairs(&[("control_v1", "code:openvpn"), ("ack_v1", "code:openvpn")])
    );
    assert_eq!(field_values(&tree, "packet_length"), [int(36), int(22)]);
    assert_eq!(field_values(&tree, "ack_packet_id"), [int(0), int(1)]);
    assert_eq!(field_values(&tree, "message_packet_id"), [int(1)]);
    assert_eq!(payload_reasons(&tree), ["undecoded"]);

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000034000100004011f6b4c0000201c0000202c35004aa0020
         c00249000002aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    );
    assert_eq!(message_names(&tree), pairs(&[("data_v2", "code:openvpn")]));
    assert_eq!(field_values(&tree, "key_id"), [int(1)]);
    assert_eq!(field_values(&tree, "peer_id"), [int(2)]);
    assert_eq!(payload_reasons(&tree), ["encrypted"]);
}

#[test]
fn socks_handshakes_and_relayed_bytes() {
    // With no ports to give a direction, a reply still reads as one.
    let names = |hex: &str| message_names(&read("socks", hex).0);
    assert_eq!(names("0500"), pairs(&[("method_selection", "code:socks")]));
    assert_eq!(names("005a0050c0000201"), pairs(&[("reply", "code:socks")]));
    assert_eq!(names("050100"), pairs(&[("greeting", "code:socks")]));

    let names = |hex: &str| message_names(&read("ethernet", hex).0);
    assert_eq!(
        names(
            "00005e00530200005e00530108004500002c000100004006f6c7c0000201c0000202c35004380000
             000100000001501820003f36000005020002"
        ),
        pairs(&[("greeting", "code:socks")])
    );

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500003a000100004006f6b9c0000201c0000202c35004380000
         00010000000150182000436b0000050100030b6578616d706c652e636f6d0050",
    );
    assert_eq!(message_names(&tree), pairs(&[("connect", "code:socks")]));
    assert_eq!(field_values(&tree, "value"), [txt("example.com")]);
    assert_eq!(field_values(&tree, "port"), [int(80)]);

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000032000100004006f6c1c0000201c0000202043804390000
         000100000001501820005da0000005000001c00002021f90",
    );
    assert_eq!(message_names(&tree), pairs(&[("reply", "code:socks")]));
    assert_eq!(field_values(&tree, "address"), [txt("192.0.2.2")]);

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000040000100004006f6b3c0000201c0000202043904380000
         000100000001501820000e7400000401005000000001626f62006578616d706c652e636f6d00",
    );
    assert_eq!(message_names(&tree), pairs(&[("connect", "code:socks")]));
    assert_eq!(field_values(&tree, "user_id"), [txt("bob")]);
    assert_eq!(field_values(&tree, "host_name"), [txt("example.com")]);

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500003b000100004006f6b8c0000201c00002020438c3500000
         000100000001501820007a580000485454502f312e3120323030204f4b0d0a0d0a",
    );
    assert!(message_names(&tree).is_empty());
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "tcp", "socks", "?(data)"]
    );
}
