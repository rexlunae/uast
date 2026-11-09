//! HTTP/2 conversations written with the `h2` library (prior knowledge and
//! upgrade), a WebSocket conversation built by hand, the HPACK examples of
//! RFC 7541 appendix C, and QUIC and HTTP/3 messages built from their
//! specifications; captures checked against `tshark -V`.

use crate::test_support::{int, read, stack, text, txt, value};
use crate::{DissectorTable, TcpFlow, read_capture, uncovered};
use uast_core::{AttributeValue, NodeId, Tree, WireNode};

/// Each direction of each TCP conversation in a capture, read and checked.
fn flows(name: &str) -> Vec<Tree> {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let tree = read_capture(&bytes, &DissectorTable::standard()).expect("reads");
    tree.check().expect("well-formed");
    assert_eq!(uncovered(&tree, bytes.len() as u64), vec![]);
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

/// The languages of the units and messages, in order.
fn languages(tree: &Tree) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| {
            matches!(
                WireNode::from_type(tree.node(id).node_type),
                Some(WireNode::Unit | WireNode::Message)
            )
        })
        .filter_map(|id| text(tree, id, "language").map(str::to_string))
        .collect()
}

/// The headers the field lines carry, in order.
fn headers(tree: &Tree) -> Vec<(String, String)> {
    tree.pre_order_ids()
        .into_iter()
        .filter_map(|id| {
            Some((
                text(tree, id, "header_name")?.to_string(),
                text(tree, id, "header_value")?.to_string(),
            ))
        })
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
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

fn flag(value: bool) -> AttributeValue {
    AttributeValue::Flag(value)
}

fn reasons(tree: &Tree) -> Vec<String> {
    of(tree, WireNode::Payload)
        .into_iter()
        .filter_map(|id| text(tree, id, "reason").map(str::to_string))
        .collect()
}

#[test]
fn http2_with_prior_knowledge_decodes_headers_and_grpc() {
    let trees = flows("h2c-flow.pcap");
    let (client, server) = (&trees[0], &trees[1]);
    assert_eq!(
        messages(client),
        [
            "preface",
            "settings",
            "settings",
            "headers",
            "headers",
            "data",
            "length_prefixed_message",
            "ping",
        ]
    );
    assert_eq!(
        headers(client),
        pairs(&[
            (":method", "GET"),
            (":path", "/index.html"),
            (":scheme", "http"),
            (":authority", "example.com"),
            ("user-agent", "uast-test/1.0"),
            (":method", "POST"),
            (":path", "/helloworld.Greeter/SayHello"),
            (":scheme", "http"),
            // From the dynamic table the first request filled.
            (":authority", "example.com"),
            ("content-type", "application/grpc"),
            ("te", "trailers"),
        ])
    );
    assert_eq!(values(client, "message_length"), [int(7)]);
    assert_eq!(values(client, "opaque_data"), [txt("3132333435363738")]);
    assert!(languages(client).contains(&"code:grpc".to_string()));

    assert_eq!(
        messages(server),
        [
            "settings",
            "settings",
            "headers",
            "data",
            "headers",
            "data",
            "length_prefixed_message",
            "headers",
        ]
    );
    assert_eq!(
        headers(server)[..3],
        pairs(&[
            (":status", "200"),
            ("content-type", "text/html"),
            ("content-length", "13"),
        ])
    );
    assert_eq!(
        headers(server)[5..],
        pairs(&[("grpc-status", "0"), ("grpc-message", "OK")])
    );
    // The page is data; the gRPC reply is a length-prefixed message.
    assert_eq!(reasons(server), ["data", "data"]);
    assert_eq!(values(server, "message_length"), [int(13)]);
    assert_eq!(values(server, "ack"), [flag(false), flag(true)]);
}

#[test]
fn an_upgrade_to_h2c_switches_after_the_101() {
    let trees = flows("h2c-upgrade.pcap");
    let (client, server) = (&trees[0], &trees[1]);
    assert_eq!(
        languages(client),
        [
            "code:http",
            "code:http@1.1",
            "code:http@2",
            "code:http@2",
            "code:http@2"
        ]
    );
    assert_eq!(messages(client), ["preface", "settings"]);
    assert_eq!(messages(server), ["settings", "settings"]);
    assert_eq!(
        languages(server)[..3],
        ["code:http", "code:http@1.1", "code:http@2"]
    );
}

#[test]
fn websocket_frames_follow_the_upgrade() {
    let trees = flows("websocket-flow.pcap");
    let (client, server) = (&trees[0], &trees[1]);
    assert_eq!(messages(client), ["text"]);
    // Unmasked with its key.
    assert_eq!(values(client, "masking_key"), [txt("37fa213d")]);
    assert_eq!(values(client, "payload"), [txt("Hello")]);
    assert_eq!(values(client, "mask"), [flag(true)]);

    assert_eq!(messages(server), ["text", "binary", "close"]);
    assert_eq!(values(server, "extended_payload_length"), [int(256)]);
    assert_eq!(values(server, "status_code"), [int(1000)]);
    assert_eq!(values(server, "reason"), [txt("bye!!")]);
}

#[test]
fn hpack_reads_the_rfc_7541_huffman_examples_and_its_dynamic_table() {
    // Appendix C.4.1 and C.4.2, each a HEADERS frame on its own stream.
    let (tree, _) = read(
        "http@2",
        "000011010500000001828684418cf1e3c2e5f23a6ba0ab90f4ff
         00000c010500000003828684be5886a8eb10649cbf",
    );
    assert_eq!(stack(&tree), ["http@2"]);
    assert_eq!(
        headers(&tree),
        pairs(&[
            (":method", "GET"),
            (":scheme", "http"),
            (":path", "/"),
            (":authority", "www.example.com"),
            (":method", "GET"),
            (":scheme", "http"),
            (":path", "/"),
            (":authority", "www.example.com"),
            ("cache-control", "no-cache"),
        ])
    );
    assert_eq!(values(&tree, "huffman"), [flag(true), flag(true)]);
    assert_eq!(values(&tree, "index")[7], int(62));
}

#[test]
fn a_frame_the_bytes_end_inside_is_a_fragment_and_a_bad_index_is_kept() {
    let (tree, _) = read("http@2", "00001000000000000168656c6c6f");
    assert_eq!(messages(&tree), ["data"]);
    assert_eq!(reasons(&tree), ["fragment"]);
    // Index 70 is past an empty dynamic table: the block stays bytes.
    let (tree, _) = read("http@2", "000001010400000001c6");
    assert_eq!(values(&tree, "header_block_fragment"), [txt("c6")]);
}

#[test]
fn quic_long_headers_are_read_and_their_payloads_kept_protected() {
    let (tree, _) = read(
        "quic",
        "c300000001088394c8f03e51570800004014808182838485868788898a
         8b8c8d8e8f90919293e1000000010004f067a55010a0a1a2a3a4a5a6a7
         a8a9aaabacadaeaf",
    );
    assert_eq!(messages(&tree), ["initial", "handshake"]);
    assert_eq!(languages(&tree)[1..], ["code:quic@1", "code:quic@1"]);
    assert_eq!(
        values(&tree, "destination_connection_id"),
        [txt("8394c8f03e515708")]
    );
    assert_eq!(values(&tree, "length"), [int(20), int(16)]);
    assert_eq!(reasons(&tree), ["encrypted", "encrypted"]);

    let (tree, _) = read("quic", "41000102030405060708090a0b0c0d0e0f10111213");
    assert_eq!(messages(&tree), ["short_header"]);
    assert_eq!(reasons(&tree), ["encrypted"]);

    let (tree, _) = read("quic", "aa000000000401020304040a0b0c0d000000016b3343cf");
    assert_eq!(messages(&tree), ["version_negotiation"]);
    assert_eq!(
        values(&tree, "supported_version"),
        [int(1), int(0x6B33_43CF)]
    );

    // Version 2 numbers Retry 0.
    let (tree, _) = read(
        "quic",
        "cf6b3343cf00040a0b0c0d746f6b656e746f6b000102030405060708090a0b0c0d0e0f",
    );
    assert_eq!(messages(&tree), ["retry"]);
    assert_eq!(languages(&tree)[1], "code:quic@2");
    assert_eq!(values(&tree, "retry_token"), [txt("746f6b656e746f6b")]);
}

#[test]
fn quic_on_udp_443() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000310001000040118e7fc000
         0201c6336407c35001bb001d00004100010203040506070809
         0a0b0c0d0e0f10111213",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "udp", "quic", "?(encrypted)"]
    );
    assert_eq!(value(&tree, "quic", "spin_bit"), int(0));
}

#[test]
fn http3_frames_with_qpack_static_references() {
    let (tree, _) = read(
        "http@3",
        "01170000d1c1500b6578616d706c652e636f6d23782d61016200056865
         6c6c6f",
    );
    assert_eq!(messages(&tree), ["headers", "data"]);
    assert_eq!(
        headers(&tree),
        pairs(&[
            (":method", "GET"),
            (":path", "/"),
            (":authority", "example.com"),
            ("x-a", "b"),
        ])
    );
    assert_eq!(reasons(&tree), ["data"]);

    let (tree, _) = read("http@3", "0004050100064400");
    assert_eq!(messages(&tree), ["control_stream", "settings"]);
    assert_eq!(values(&tree, "value"), [int(0), int(1024)]);
}

#[test]
fn grpc_reads_length_prefixed_messages_alone() {
    let (tree, _) = read("grpc", "00000000070a05776f726c64000000000301");
    assert_eq!(values(&tree, "message_length"), [int(7), int(3)]);
    assert_eq!(reasons(&tree), ["data", "fragment"]);
}

#[test]
fn an_extension_frame_may_open_http2() {
    let (tree, _) = read(
        "http@2",
        "0000000a0000000000 0000080600000000000102030405060708",
    );
    assert_eq!(messages(&tree).len(), 2);
    assert_eq!(messages(&tree)[1], "ping");
}

#[test]
fn a_grpc_message_goes_on_across_data_frames() {
    // HEADERS naming gRPC's content type, then a ten-byte message split over
    // two DATA frames, a prefix split over two more, and a whole message.
    let (tree, _) = read(
        "http@2",
        "0000130104000000010f10106170706c69636174696f6e2f67727063
         00000a00000000000100000000 0a0102030405
         0000050000000000 01060708090a
         000002000000000001 0000
         000004000000000001 000001ff
         000006000000000001 0000000001aa",
    );
    assert_eq!(values(&tree, "message_length"), [int(10), int(1)]);
    assert_eq!(
        reasons(&tree),
        [
            "fragment", "fragment", "fragment", "fragment", "fragment", "data"
        ]
    );
}

#[test]
fn a_websocket_frame_header_the_bytes_end_inside_is_a_fragment() {
    let (tree, _) = read("websocket", "81014181");
    assert_eq!(messages(&tree), ["text"]);
    assert_eq!(reasons(&tree), ["fragment"]);
}
