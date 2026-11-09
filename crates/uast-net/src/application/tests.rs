//! Messages built with scapy and checked against `tshark -V`, carried in
//! Ethernet, IP and UDP so each is found by its port.

use crate::DissectorTable;
use crate::test_support::{bytes, int, option_kinds, read, stack, text, txt, units, value};
use uast_core::{AttributeValue, WireNode};

#[test]
fn a_dns_response_with_a_compressed_name_and_edns() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500007f0001000040118e31c000
         0201c6336407003514b4006b3c231234818000010002000000010765
         78616d706c6503636f6d0000010001076578616d706c6503636f6d00
         000100010000012c00045db8d822076578616d706c6503636f6d0000
         0f00010000003c0009000a046d61696cc00c00002904d00000800000
         00",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "dns"]);
    assert_eq!(value(&tree, "dns", "id"), int(0x1234));
    assert_eq!(value(&tree, "dns", "qr"), int(1));
    assert_eq!(value(&tree, "dns", "ra"), int(1));
    assert_eq!(value(&tree, "dns", "ancount"), int(2));
    assert_eq!(value(&tree, "dns", "name"), txt("example.com"));
    assert_eq!(value(&tree, "dns", "address"), txt("93.184.216.34"));
    assert_eq!(value(&tree, "dns", "preference"), int(10));
    assert_eq!(value(&tree, "dns", "exchange"), txt("mail.example.com"));
    assert_eq!(value(&tree, "dns", "edns_flags"), int(0x8000));
    // The question, answer and additional sections; authority is empty.
    let unit = units(&tree, "dns")[0];
    let sections: Vec<&str> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Option))
        .filter_map(|id| text(&tree, id, "kind"))
        .collect();
    assert_eq!(sections, ["question", "answer", "additional"]);

    // `mail` is followed by a pointer to offset 12, the question's first label.
    let pointer = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| text(&tree, id, "name") == Some("pointer"))
        .expect("a pointer");
    assert_eq!(tree.node(pointer).attribute("value"), Some(&int(12)));
    let Some(&AttributeValue::NodeRef(target)) = tree.node(pointer).attribute("target") else {
        panic!("a pointer refers to its label");
    };
    assert_eq!(text(&tree, target, "name"), Some("label"));
    assert_eq!(text(&tree, target, "value"), Some("example"));
    assert_eq!(
        tree.node(target).span.start,
        tree.node(unit).span.start + 12
    );
}

#[test]
fn a_pointer_to_where_no_label_begins_is_malformed() {
    let mut frame = bytes(
        "001b213a4f5d001b213a4f5c08004500007f0001000040118e31c000
         0201c6336407003514b4006b3c231234818000010002000000010765
         78616d706c6503636f6d0000010001076578616d706c6503636f6d00
         000100010000012c00045db8d822076578616d706c6503636f6d0000
         0f00010000003c0009000a046d61696cc00c00002904d00000800000
         00",
    );
    // The pointer after `mail` is the frame's 12th-from-last two bytes.
    let at = frame.len() - 13;
    assert_eq!(frame[at..at + 2], [0xc0, 0x0c]);
    frame[at + 1] = 0x0d;
    let tree = DissectorTable::standard()
        .dissect(&"ethernet".parse().expect("a grammar"), &frame)
        .expect("reads");
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "dns(malformed)"]);
}

#[test]
fn mdns_and_llmnr_have_their_own_flags() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500005a0001000040118e56c000
         0201c633640714e914e90046dc490000850000010001000000000377
         7777076578616d706c6503636f6d0000010001077072696e74657205
         6c6f63616c0000018001000000780004c0000209",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "mdns"]);
    assert_eq!(value(&tree, "mdns", "aa"), int(1));
    assert_eq!(value(&tree, "mdns", "unicast_response"), int(0));
    assert_eq!(value(&tree, "mdns", "cache_flush"), int(1));
    assert_eq!(value(&tree, "mdns", "class"), int(1));
    assert_eq!(value(&tree, "mdns", "address"), txt("192.0.2.9"));

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000320001000040118e7ec000
         0201c6336407c35014eb001e53540007000000010000000000000468
         6f73740000010001",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "llmnr"]);
    assert_eq!(value(&tree, "llmnr", "id"), int(7));
    assert_eq!(value(&tree, "llmnr", "conflict"), int(0));
    assert_eq!(value(&tree, "llmnr", "name"), txt("host"));
}

#[test]
fn a_dhcp_discover_and_its_options() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500011a00010000401179d30000
         0000ffffffff0044004301060d7501010600deadbeef000000000000
         0000000000000000000000000000001b213a4f5c0000000000000000
         00000000000000000000000000000000000000000000000000000000
         00000000000000000000000000000000000000000000000000000000
         00000000000000000000000000000000000000000000000000000000
         00000000000000000000000000000000000000000000000000000000
         00000000000000000000000000000000000000000000000000000000
         00000000000000000000000000000000000000000000000000000000
         00000000000000000000000000000000000000000000000000006382
         536335010137030103060c03626f78ff",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "dhcp"]);
    assert_eq!(value(&tree, "dhcp", "op"), int(1));
    assert_eq!(value(&tree, "dhcp", "xid"), int(0xdeadbeef));
    assert_eq!(value(&tree, "dhcp", "chaddr"), txt("00:1b:21:3a:4f:5c"));
    assert_eq!(value(&tree, "dhcp", "magic_cookie"), txt("63825363"));
    // Message type, parameter request list, host name, end.
    assert_eq!(option_kinds(&tree, "dhcp"), [53, 55, 12, 255]);
    assert_eq!(value(&tree, "dhcp", "message_type"), int(1));
    assert_eq!(value(&tree, "dhcp", "text"), txt("box"));
}

#[test]
fn a_dhcpv6_solicit() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c86dd600000000030114020010db80000
         0000000000000000000120010db80000000000000000000000020222
         02230030f991011234560001000a00030001001b213a4f5c00080002
         00000003000c000000010000000000000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv6", "udp", "dhcpv6"]);
    assert_eq!(value(&tree, "dhcpv6", "message_type"), int(1));
    assert_eq!(value(&tree, "dhcpv6", "transaction_id"), int(0x123456));
    // Client identifier, elapsed time, a non-temporary address association.
    assert_eq!(option_kinds(&tree, "dhcpv6"), [1, 8, 3]);
    assert_eq!(value(&tree, "dhcpv6", "data"), txt("00030001001b213a4f5c"));
    assert_eq!(value(&tree, "dhcpv6", "iaid"), int(1));
}

#[test]
fn an_ntp_client_request_has_a_signed_precision() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500004c0001000040118e64c000
         0201c6336407007b007b00386581230006ec00000000000000000000
         00000000000000000000ee9bf6b2a41f60000000000000000000ee9b
         f6b2a4201000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "ntp"]);
    assert_eq!(value(&tree, "ntp", "version"), int(4));
    assert_eq!(value(&tree, "ntp", "mode"), int(3));
    assert_eq!(value(&tree, "ntp", "poll"), int(6));
    assert_eq!(value(&tree, "ntp", "precision"), int(-20));
}

#[test]
fn tftp_rip_netbios_and_radius() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500002d0001000040118e83c000
         0201c6336407c3510045001918dc0001626f6f742e696d67006f6374
         657400",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "tftp"]);
    assert_eq!(value(&tree, "tftp", "opcode"), int(1));
    assert_eq!(value(&tree, "tftp", "filename"), txt("boot.img"));
    assert_eq!(value(&tree, "tftp", "mode"), txt("octet"));

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c080045000048000100004011d899c000
         0201e0000009020802080034435002020000000200000a010000ffff
         00000000000000000002000200000a020000ffff0000000000000000
         0010",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "rip"]);
    assert_eq!(value(&tree, "rip", "command"), int(2));
    assert_eq!(value(&tree, "rip", "version"), int(2));
    assert_eq!(value(&tree, "rip", "address"), txt("10.1.0.0"));
    assert_eq!(value(&tree, "rip", "mask"), txt("255.255.0.0"));
    assert_eq!(value(&tree, "rip", "metric"), int(2));

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500004e000100004011f59dc000
         0201c00002ff00890089003a83ea8001011000010000000000002046
         4845504643454c454846434550464646414341434143414341434143
         4141410000200001",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "netbios"]);
    assert_eq!(value(&tree, "netbios", "broadcast"), int(1));
    assert_eq!(value(&tree, "netbios", "rd"), int(1));
    assert_eq!(value(&tree, "netbios", "name"), txt("WORKGROUP<00>"));
    assert_eq!(value(&tree, "netbios", "type"), int(32));

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500004d0001000040118e63c000
         0201c6336407c3520714003949370105003100010203040506070809
         0a0b0c0d0e0f010765726963610406c00002010506000000071a0a00
         00000901046869",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "radius"]);
    assert_eq!(value(&tree, "radius", "code"), int(1));
    assert_eq!(value(&tree, "radius", "identifier"), int(5));
    // User-Name, NAS-IP-Address, NAS-Port, Vendor-Specific.
    assert_eq!(option_kinds(&tree, "radius"), [1, 4, 5, 26]);
    assert_eq!(value(&tree, "radius", "value"), txt("erica"));
    assert_eq!(value(&tree, "radius", "vendor_id"), int(9));
}

#[test]
fn the_netbios_session_and_datagram_services() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c080045000031000100004006f6c2c000
         0201c0000202c353008b000000010000000150182000894300000000
         0005ff534d4272",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "tcp", "netbios", "smb(truncated)"]
    );
    assert_eq!(value(&tree, "netbios", "type"), int(0));
    assert_eq!(value(&tree, "netbios", "length"), int(5));

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c080045000073000100004011f578c000
         0201c00002ff008a008a005f6cd311020055c0000201008a00490000
         20454945504644464543414341434143414341434143414341434143
         41434141410020464845504643454c45484643455046464641434143
         414341434143414341414100ff534d4225",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "udp", "netbios", "smb(truncated)"]
    );
    assert_eq!(value(&tree, "netbios", "type"), int(0x11));
    assert_eq!(value(&tree, "netbios", "datagram_id"), int(0x55));
    assert_eq!(value(&tree, "netbios", "source_ip"), txt("192.0.2.1"));
    assert_eq!(value(&tree, "netbios", "datagram_length"), int(73));
    assert_eq!(value(&tree, "netbios", "source_name"), txt("HOST<00>"));
    assert_eq!(
        value(&tree, "netbios", "destination_name"),
        txt("WORKGROUP<00>")
    );
}

/// Every field called `name`'s dotted value, in order.
fn names(tree: &uast_core::Tree) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| text(tree, id, "name") == Some("name"))
        .filter_map(|id| text(tree, id, "value").map(str::to_string))
        .collect()
}

#[test]
fn dns_over_tcp_counts_its_pointers_from_after_the_length() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000570001000040068e64c000
         0201c633640700359c40000003e8000000015018200056ad0000002d
         424281800001000100000000076578616d706c6503636f6d00000100
         01c00c000100010000012c00045db8d822",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "dns"]);
    assert_eq!(value(&tree, "dns", "length"), int(0x2d));
    assert_eq!(value(&tree, "dns", "id"), int(0x4242));
    assert_eq!(names(&tree), ["example.com", "example.com"]);
    assert_eq!(value(&tree, "dns", "address"), txt("93.184.216.34"));
}

#[test]
fn a_udp_dns_id_that_looks_like_a_length_is_an_id() {
    // The id, 28, is the message's length less two: over TCP it would be
    // the length prefix, but this came over UDP.
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500003a0001000040118e76c000
         0201c63364079c4000350026f19b001c010000010000000000000468
         6f7374076578616d706c650000010001",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "dns"]);
    assert_eq!(value(&tree, "dns", "id"), int(28));
    assert_eq!(value(&tree, "dns", "rd"), int(1));
    assert_eq!(names(&tree), ["host.example"]);
}

#[test]
fn a_pointer_may_reach_the_root_alone() {
    // A question for the root's name servers; the answer's owner is a
    // pointer to the question's root label.
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500004d0001000040118e63c000
         0201c633640700359c40003984b31234818000010001000000000000
         020001c00c0002000100000e10001401610c726f6f742d7365727665
         7273036e657400",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "dns"]);
    assert_eq!(names(&tree), [".", "."]);
}

#[test]
fn a_dhcpv6_relay_carries_the_message_it_relays() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c86dd600000000038114020010db80000
         00000000000000000001ff0500000000000000000000000100030223
         0223003860b30c0020010db8000000000000000000000001fe800000
         0000000000000000000000010009000a01123456000800020000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv6", "udp", "dhcpv6"]);
    assert_eq!(value(&tree, "dhcpv6", "message_type"), int(12));
    assert_eq!(value(&tree, "dhcpv6", "peer_address"), txt("fe80::1"));
    assert_eq!(option_kinds(&tree, "dhcpv6"), [9]);
    // The relayed solicit's header and its elapsed time option.
    assert_eq!(value(&tree, "dhcpv6", "transaction_id"), int(0x123456));
    assert_eq!(value(&tree, "dhcpv6", "elapsed"), int(0));
}

#[test]
fn ntp_extensions_and_macs_are_told_apart_by_length() {
    // A 28-byte extension with no MAC after it.
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000680001000040118e48c000
         0201c6336407007b007b0054bcfb230006ec00000000000000000000
         0000000000000000000000000000000000000000000000000000ee9b
         f6b2a42010000104001c0102030405060708090a0b0c0d0e0f101112
         131415161718",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "ntp"]);
    assert_eq!(option_kinds(&tree, "ntp"), [0x0104]);
    assert_eq!(
        value(&tree, "ntp", "value"),
        txt("0102030405060708090a0b0c0d0e0f101112131415161718")
    );

    // Sixteen bytes after the header: too short to end a packet as an
    // extension (RFC 7822 §7.5.1.4 asks 28), so a key id and digest.
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500005c0001000040118e54c000
         0201c6336407007b007b00484ebf230006ec00000000000000000000
         0000000000000000000000000000000000000000000000000000ee9b
         f6b2a420100000010010000000000000000000000000",
    );
    assert_eq!(option_kinds(&tree, "ntp"), Vec::<i64>::new());
    assert_eq!(value(&tree, "ntp", "key_id"), int(0x0001_0010));
}

#[test]
fn every_dns_message_in_a_tcp_segment_keeps_its_length() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000620001000040068e59c000
         0201c63364079c4000350000000100000001501820008b640000001b
         0101010000010000000000000161076578616d706c65000001000100
         1b0202010000010000000000000162076578616d706c650000010001",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "dns", "dns"]);
    let ids: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| text(&tree, id, "name") == Some("id"))
        .filter_map(|id| tree.node(id).attribute("value").cloned())
        .collect();
    assert_eq!(ids, [int(0x0101), int(0x0202)]);
    assert_eq!(names(&tree), ["a.example", "b.example"]);
}

#[test]
fn a_lone_dns_message_says_which_transport_framed_it() {
    let framed = bytes(
        "001b0101010000010000000000000161076578616d706c6500000100
        01",
    );
    let dns: uast_core::Grammar = "dns".parse().expect("a grammar");
    let tree = DissectorTable::standard()
        .dissect_over(&dns, crate::Transport::Tcp, &framed)
        .expect("reads");
    assert_eq!(value(&tree, "dns", "length"), int(0x1b));
    assert_eq!(value(&tree, "dns", "id"), int(0x0101));
    // Without a transport the message is read as it would be over UDP.
    let tree = DissectorTable::standard()
        .dissect(&dns, &framed[2..])
        .expect("reads");
    assert_eq!(value(&tree, "dns", "id"), int(0x0101));
}

/// A solicit inside `relays` relay-forwards, outermost first.
fn relayed_solicit(relays: usize) -> Vec<u8> {
    let mut message = vec![1, 0x12, 0x34, 0x56];
    for _ in 0..relays {
        let mut relay = vec![12, 0];
        relay.extend([0; 32]);
        relay.extend([0, 9]);
        relay.extend(u16::try_from(message.len()).expect("fits").to_be_bytes());
        relay.extend(message);
        message = relay;
    }
    message
}

#[test]
fn thirty_two_relays_still_carry_the_client_message() {
    let dhcpv6: uast_core::Grammar = "dhcpv6".parse().expect("a grammar");
    let count = |relays| {
        let tree = DissectorTable::standard()
            .dissect(&dhcpv6, &relayed_solicit(relays))
            .expect("reads");
        let types = tree
            .pre_order_ids()
            .into_iter()
            .filter(|&id| text(&tree, id, "name") == Some("message_type"))
            .count();
        (types, value_or_none(&tree, "transaction_id"))
    };
    assert_eq!(count(32), (33, Some(int(0x123456))));
    // A 33rd relay is past the limit: it stays hex, and so does what it holds.
    assert_eq!(count(33).0, 32);
    assert_eq!(count(33).1, None);
}

fn value_or_none(tree: &uast_core::Tree, name: &str) -> Option<AttributeValue> {
    tree.pre_order_ids()
        .into_iter()
        .find(|&id| text(tree, id, "name") == Some(name))
        .and_then(|id| tree.node(id).attribute("value").cloned())
}

#[test]
fn only_a_relay_carries_a_relayed_message() {
    // A solicit holding option 9 around another solicit, nested deeply: only
    // relays hold messages, so the first option 9 stays hex.
    let mut message = vec![1, 0, 0, 1];
    for _ in 0..4000 {
        let mut outer = vec![1, 0, 0, 1, 0, 9];
        outer.extend(
            u16::try_from(message.len().min(0xffff))
                .expect("fits")
                .to_be_bytes(),
        );
        outer.extend(&message);
        if outer.len() > 0xffff {
            break;
        }
        message = outer;
    }
    let dhcpv6: uast_core::Grammar = "dhcpv6".parse().expect("a grammar");
    let tree = DissectorTable::standard()
        .dissect(&dhcpv6, &message)
        .expect("reads");
    assert_eq!(option_kinds(&tree, "dhcpv6"), [9]);
    let types = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| text(&tree, id, "name") == Some("message_type"))
        .count();
    assert_eq!(types, 1);
}
