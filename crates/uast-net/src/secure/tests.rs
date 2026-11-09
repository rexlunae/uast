//! Handshakes captured from `openssl s_server` and `s_client` over the
//! loopback interface, with the ports moved to the registered ones, and
//! conversations and messages built with scapy, all checked against
//! `tshark -V`.

use crate::test_support::{bytes, int, read, stack, text, txt, value};
use crate::{DissectorTable, TcpFlow, read_capture, uncovered};
use uast_core::{AttributeValue, NodeId, Tree, WireNode};

/// A capture from the test data, read and checked.
fn capture(name: &str) -> (Tree, Vec<u8>) {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let tree = read_capture(&bytes, &DissectorTable::standard()).expect("reads");
    tree.check().expect("well-formed");
    assert_eq!(
        uncovered(&tree, bytes.len() as u64),
        vec![],
        "every byte is placed"
    );
    (tree, bytes)
}

/// Each direction of each TCP conversation in a capture, read and checked.
fn flows(name: &str) -> Vec<Tree> {
    let (tree, bytes) = capture(name);
    TcpFlow::from_capture(&tree, &bytes)
        .iter()
        .map(|flow| {
            let tree = flow.to_tree(&DissectorTable::standard()).expect("reads");
            tree.check().expect("well-formed");
            assert_eq!(uncovered(&tree, flow.stream.len() as u64), vec![]);
            tree
        })
        .collect()
}

fn of(tree: &Tree, wanted: WireNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| WireNode::from_type(tree.node(id).node_type) == Some(wanted))
        .collect()
}

/// The messages' names, in order.
fn messages(tree: &Tree) -> Vec<String> {
    of(tree, WireNode::Message)
        .into_iter()
        .filter_map(|id| text(tree, id, "name").map(str::to_string))
        .collect()
}

/// The messages' languages, in order.
fn languages(tree: &Tree) -> Vec<String> {
    of(tree, WireNode::Message)
        .into_iter()
        .filter_map(|id| text(tree, id, "language").map(str::to_string))
        .collect()
}

/// Every field named `name`, in order, with its `value`.
fn values(tree: &Tree, name: &str) -> Vec<AttributeValue> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| text(tree, id, "name") == Some(name))
        .filter_map(|id| tree.node(id).attribute("value").cloned())
        .collect()
}

/// Whether any node is named `name`.
fn has(tree: &Tree, name: &str) -> bool {
    tree.pre_order_ids()
        .into_iter()
        .any(|id| text(tree, id, "name") == Some(name))
}

/// The reasons the payloads give, in order.
fn reasons(tree: &Tree) -> Vec<String> {
    of(tree, WireNode::Payload)
        .into_iter()
        .filter_map(|id| text(tree, id, "reason").map(str::to_string))
        .collect()
}

fn txts(values: &[&str]) -> Vec<AttributeValue> {
    values.iter().map(|value| txt(value)).collect()
}

#[test]
fn a_tls_1_2_handshake_reads_to_the_change_of_cipher_spec() {
    let trees = flows("tls12-flow.pcap");
    assert_eq!(trees.len(), 2);
    let (client, server) = (&trees[0], &trees[1]);

    assert_eq!(
        messages(client),
        [
            "handshake",
            "handshake",
            "change_cipher_spec",
            "handshake",
            "alert"
        ]
    );
    // A client says TLS 1.0 on its first record, for old servers' sake.
    assert_eq!(languages(client)[..2], ["code:tls@1.0", "code:tls@1.2"]);
    assert!(has(client, "client_hello"));
    assert_eq!(values(client, "host_name"), [txt("example.com")]);
    assert_eq!(values(client, "protocol"), txts(&["h2", "http/1.1"]));
    assert_eq!(values(client, "cipher_suite").len(), 28);
    // The Finished after the change of cipher spec, and the closing alert.
    assert_eq!(reasons(client), ["encrypted", "encrypted"]);

    assert_eq!(
        messages(server),
        [
            "handshake",
            "handshake",
            "handshake",
            "handshake",
            "handshake",
            "change_cipher_spec",
            "handshake",
            "alert",
        ]
    );
    for message in [
        "server_hello",
        "certificate",
        "server_key_exchange",
        "server_hello_done",
        "new_session_ticket",
    ] {
        assert!(has(server, message), "{message}");
    }
    assert_eq!(values(server, "protocol"), [txt("h2")]);
    // ECDHE-ECDSA-AES256-GCM-SHA384.
    assert_eq!(values(server, "cipher_suite"), [int(0xC02C)]);
    // The certificate is read as X.509.
    assert!(values(server, "value").contains(&txt("example.com")));
    assert!(has(server, "subject_public_key_info"));
    assert_eq!(reasons(server), ["encrypted", "encrypted"]);
}

#[test]
fn a_tls_1_3_handshake_is_sealed_after_the_server_hello() {
    let trees = flows("tls13-flow.pcap");
    let (client, server) = (&trees[0], &trees[1]);
    assert_eq!(values(client, "version")[1], txt("TLS 1.2"));
    // supported_versions offers 1.3 alone, and the server picks it.
    assert!(values(client, "version").contains(&txt("TLS 1.3")));
    assert!(has(client, "key_share_entry"));
    assert_eq!(values(server, "version").last(), Some(&txt("TLS 1.2")));
    assert!(values(server, "version").contains(&txt("TLS 1.3")));
    assert_eq!(
        messages(server)[..3],
        ["handshake", "change_cipher_spec", "application_data"]
    );
    assert!(has(server, "server_hello"));
    assert!(!has(server, "certificate"), "TLS 1.3 seals the certificate");
    assert!(reasons(server).iter().all(|reason| reason == "encrypted"));
    assert_eq!(reasons(server).len(), 7);
}

#[test]
fn dtls_reads_cookies_epochs_and_fragments() {
    let (tree, _) = capture("dtls12.pcap");
    let dtls = |message: &str| has(&tree, message);
    assert!(dtls("hello_verify_request"));
    assert_eq!(values(&tree, "cookie").len(), 0, "cookies are groups");
    assert!(has(&tree, "cookie"));
    assert_eq!(
        values(&tree, "host_name"),
        txts(&["example.com", "example.com"])
    );
    // The certificate is sent in three pieces, each a fragment.
    let offsets = values(&tree, "fragment_offset");
    assert!(offsets.contains(&int(117)) && offsets.contains(&int(320)));
    assert_eq!(
        reasons(&tree)
            .iter()
            .filter(|reason| *reason == "fragment")
            .count(),
        5
    );
    // Epoch 1 is sealed: the two Finished messages and the two alerts.
    assert_eq!(
        reasons(&tree)
            .iter()
            .filter(|reason| *reason == "encrypted")
            .count(),
        4
    );
    assert!(values(&tree, "epoch").contains(&int(1)));
    assert!(languages(&tree).contains(&"code:dtls@1.2".to_string()));
}

#[test]
fn ssl_2_hellos_and_what_follows_them() {
    let trees = flows("ssl2-flow.pcap");
    let (client, server) = (&trees[0], &trees[1]);
    assert_eq!(languages(client), ["code:ssl@2.0"]);
    assert!(has(client, "client_hello"));
    assert_eq!(values(client, "version"), [txt("SSL 2.0")]);
    assert_eq!(
        values(client, "cipher_spec"),
        [int(0x010080), int(0x0700C0), int(0x030080)]
    );
    assert_eq!(values(client, "challenge").len(), 1);

    assert_eq!(languages(server), ["code:ssl@2.0", "code:ssl@2.0"]);
    assert!(has(server, "server_hello"));
    assert!(has(server, "tbs_certificate"));
    assert_eq!(values(server, "connection_id").len(), 1);
    // After the SERVER-HELLO every record is sealed.
    assert_eq!(reasons(server), ["encrypted"]);
}

#[test]
fn a_version_2_hello_can_offer_tls() {
    let (tree, _) = read(
        "ethernet",
        "         001b213a4f5d001b213a4f5c0800450000490001000040068e72c000
         0201c6336407c50c01bb000000010000000150182000cf1b0000801f
         01030100060000001000002f000035000102030405060708090a0b0c
         0d0e0f",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "tls"]);
    assert_eq!(value(&tree, "tls", "version"), txt("TLS 1.0"));
    assert_eq!(values(&tree, "cipher_spec"), [int(0x2F), int(0x35)]);
}

#[test]
fn ssh_2_reads_the_key_exchange_and_stops_at_new_keys() {
    let trees = flows("ssh-flow.pcap");
    let (client, server) = (&trees[0], &trees[1]);
    assert_eq!(
        messages(client),
        ["identification", "kexinit", "kexdh_init", "newkeys"]
    );
    assert_eq!(values(client, "proto_version"), [txt("2.0")]);
    assert_eq!(values(client, "software_version"), [txt("OpenSSH_9.6p1")]);
    assert_eq!(values(client, "comments"), [txt("Ubuntu-3ubuntu13")]);
    let names = values(client, "name");
    assert_eq!(names[..2], txts(&["curve25519-sha256", "ext-info-c"]));
    assert!(names.contains(&txt("zlib@openssh.com")));
    assert_eq!(reasons(client), ["encrypted"]);
    assert!(
        languages(client)
            .iter()
            .all(|language| language == "code:ssh@2")
    );

    assert_eq!(
        messages(server),
        [
            "banner",
            "identification",
            "kexinit",
            "kexdh_reply",
            "newkeys"
        ]
    );
    assert_eq!(
        values(server, "banner"),
        [txt("Welcome to the example server")]
    );
    assert_eq!(
        values(server, "identification"),
        [txt("SSH-2.0-OpenSSH_8.9")]
    );
    assert!(has(server, "host_key") && has(server, "signature"));
    assert!(values(server, "value").contains(&txt("ssh-ed25519")));
    assert_eq!(reasons(server), ["encrypted"]);
}

#[test]
fn ssh_1_checks_the_crc_of_the_public_key() {
    let (tree, _) = read(
        "ethernet",
        "         001b213a4f5d001b213a4f5c08004500006b0001000040068e50c633
         6407c00002010016c367000000010000000150182000143900005353
         482d312e352d312e322e32370a00000016a0a1020001020304050607
         00000300001101000198daec19acf76c1605546567f8b229e8df627b
         598bb859589dc95871",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "tcp", "ssh", "?(encrypted)"]
    );
    assert_eq!(languages(&tree), ["code:ssh@1", "code:ssh@1"]);
    assert_eq!(messages(&tree), ["identification", "public_key"]);
    assert_eq!(value(&tree, "ssh", "packet_length"), int(22));
    assert_eq!(value(&tree, "ssh", "packet_type"), int(2));
    let key = of(&tree, WireNode::Message)[1];
    assert_eq!(
        tree.node(key).attribute("crc_valid"),
        Some(&AttributeValue::Flag(true))
    );
}

#[test]
fn an_ikev1_main_mode_offer() {
    let (tree, _) = read(
        "ethernet",
        "         001b213a4f5d001b213a4f5c0800450000840001000040118e2cc000
         0201c633640701f401f400705a511122334455667788000000000000
         00000110020000000000000000680d00003800000001000000010000
         002c01010001000000240101000080010007800e0080800200028004
         000280030001800b0001800c7080000000144a131c81070358455c57
         28f20e95452f",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "ike"]);
    assert_eq!(
        value(&tree, "ike", "initiator_spi"),
        txt("1122334455667788")
    );
    assert_eq!(value(&tree, "ike", "major_version"), int(1));
    assert_eq!(value(&tree, "ike", "exchange_type"), int(2));
    assert_eq!(value(&tree, "ike", "doi"), int(1));
    assert_eq!(value(&tree, "ike", "transform_id"), int(1));
    // AES-CBC, 128 bits, SHA, group 2, pre-shared key, seconds, 28800.
    assert_eq!(
        values(&tree, "attribute_value"),
        [int(7), int(128), int(2), int(2), int(1), int(1), int(28800)]
    );
    assert_eq!(
        values(&tree, "vendor_id"),
        [txt("4a131c81070358455c5728f20e95452f")]
    );
}

#[test]
fn an_ikev2_sa_init_offer() {
    let (tree, _) = read(
        "ethernet",
        "         001b213a4f5d001b213a4f5c0800450000c80001000040118de8c000
         0201c633640701f401f400b4156e8899aabbccddeeff000000000000
         00002120220800000000000000ac2200002800000024010100030300
         000c01000014800e01000300000802000007000000080400001f2800
         0028001f0000000102030405060708090a0b0c0d0e0f101112131415
         161718191a1b1c1d1e1f290000246465666768696a6b6c6d6e6f7071
         72737475767778797a7b7c7d7e7f808182830000001c000040040001
         02030405060708090a0b0c0d0e0f10111213",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "ike"]);
    assert_eq!(value(&tree, "ike", "major_version"), int(2));
    assert_eq!(value(&tree, "ike", "exchange_type"), int(34));
    assert_eq!(value(&tree, "ike", "initiator"), int(1));
    assert_eq!(values(&tree, "transform_type"), [int(1), int(2), int(4)]);
    assert_eq!(values(&tree, "transform_id"), [int(20), int(7), int(31)]);
    assert_eq!(values(&tree, "dh_group"), [int(31)]);
    assert_eq!(values(&tree, "notify_message_type"), [int(16388)]);
    assert!(has(&tree, "nonce_data"));
}

#[test]
fn ike_on_4500_follows_a_marker_and_is_sealed_inside_sk() {
    let (tree, _) = read(
        "ethernet",
        "         001b213a4f5d001b213a4f5c0800450000900001000040118e20c000
         0201c633640711941194007c2e6f000000008899aabbccddeeff0102
         0304050607082e202308000000010000007023000054000102030405
         060708090a0b0c0d0e0f6e89bc4b40f65571ac6843f57435ea9851ff
         56c7e91a032c1c6dbf8b296cfc68b18628c885b3b42686b6915f21dd
         1f4d00000000000000000000000000000000",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "udp", "ike", "?(encrypted)"]
    );
    assert_eq!(value(&tree, "ike", "non_esp_marker"), int(0));
    assert_eq!(value(&tree, "ike", "exchange_type"), int(35));
    assert_eq!(reasons(&tree), ["encrypted"]);

    let (tree, _) = read(
        "ethernet",
        "         001b213a4f5d001b213a4f5c08004500004c0001000040118e64c000
         0201c6336407119411940038ba9dc0ffee0100000007e793ae02ebf9
         c7eb7b988a28af8f88b1c05c535e3f5c8b434b78069eeb9e2e19877b
         cc4077d9e935",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "udp", "ike", "esp", "?(encrypted)"]
    );
    assert_eq!(value(&tree, "esp", "sequence"), int(7));

    let (tree, _) = read(
        "ethernet",
        "         001b213a4f5d001b213a4f5c08004500001d0001000040118e93c000
         0201c6336407119411940009f176ff",
    );
    assert_eq!(value(&tree, "ike", "nat_keepalive"), int(255));
}

#[test]
fn a_server_hello_with_the_retry_random_is_a_hello_retry_request() {
    let (tree, _) = read(
        "tls",
        "1603030038020000340303cf21ad74e59a6111be1d8c021e65b891c2a2
         11167abb8c5e079e09e2c8a8339c00130100000c002b00020304003300
         020017",
    );
    assert!(has(&tree, "hello_retry_request"));
    assert!(!has(&tree, "server_hello"));
    // The key share it asks for names only a group: x25519 is 0x001D,
    // secp256r1 0x0017.
    assert_eq!(values(&tree, "group"), [int(0x17)]);
    assert!(values(&tree, "version").contains(&txt("TLS 1.3")));
}

#[test]
fn a_record_the_bytes_end_inside_keeps_its_rest_as_a_fragment() {
    let (tree, _) = read(
        "tls",
        "1603010200010001fc0000000000000000000000000000000000000000",
    );
    assert_eq!(messages(&tree), ["handshake"]);
    assert_eq!(value(&tree, "tls", "length"), int(0x200));
    assert_eq!(reasons(&tree), ["fragment"]);
}

#[test]
fn bytes_that_open_with_no_record_are_refused() {
    let table = DissectorTable::standard();
    let tls = "tls".parse().expect("a grammar");
    for hex in [
        "8c0f1e2d3c4b5a69788796a5b4c3d2e1",
        "4f0f1e2d3c4b5a69788796a5b4c3d2e1",
    ] {
        assert!(table.dissect(&tls, &bytes(hex)).is_err(), "{hex}");
    }
    let (tree, _) = read("ssh", "8c0f1e2d3c4b5a69788796a5b4c3d2e1");
    assert_eq!(stack(&tree), ["ssh", "?(encrypted)"]);
}

#[test]
fn dtls_1_3_unified_headers_are_sealed() {
    let (tree, _) = read("dtls", "2f123400080001020304050607230500000000");
    assert_eq!(messages(&tree), ["ciphertext", "ciphertext"]);
    assert_eq!(values(&tree, "epoch"), [int(3), int(3)]);
    assert_eq!(values(&tree, "sequence_number"), [int(0x1234), int(5)]);
    assert_eq!(values(&tree, "length"), [int(8)]);
    assert_eq!(reasons(&tree), ["encrypted", "encrypted"]);
}

#[test]
fn a_retry_client_hello_after_the_compatibility_change_of_cipher_spec_is_read() {
    let (tree, _) = read(
        "tls",
        "1603010036010000320303aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
         aaaaaaaaaaaaaaaaaaaaaaaaaaaa000002130101000007002b00030203
         041403030001011603030036010000320303bbbbbbbbbbbbbbbbbbbbbb
         bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb0000021301010000
         07002b00030203041703030020303132333435363738393a3b3c3d3e3f
         404142434445464748494a4b4c4d4e4f",
    );
    assert_eq!(
        messages(&tree),
        [
            "handshake",
            "change_cipher_spec",
            "handshake",
            "application_data"
        ]
    );
    assert_eq!(
        values(&tree, "random"),
        txts(&[&"aa".repeat(32), &"bb".repeat(32)])
    );
    assert_eq!(reasons(&tree), ["encrypted"]);
}

#[test]
fn a_dtls_1_3_client_hello_has_no_cookie() {
    let (tree, _) = read(
        "dtls",
        "16fefd0000000000000000003e010000320000000000000032fefd0000
         0000000000000000000000000000000000000000000000000000000000
         00000002130101000007002b000302fefc",
    );
    assert!(!has(&tree, "cookie"));
    assert_eq!(values(&tree, "cipher_suite"), [int(0x1301)]);
    assert!(values(&tree, "version").contains(&txt("DTLS 1.3")));
}

#[test]
fn bytes_on_port_500_that_are_not_ike_are_refused_not_esp() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000240001000040118e8cc000
         0201c633640701f401f40010fe541122334455667788",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "ike(truncated)"]);
}
