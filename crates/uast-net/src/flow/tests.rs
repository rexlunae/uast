//! Conversations built with scapy and followed with `tshark -z follow,tcp`.

use super::{FlowKey, TcpFlow};
use crate::{DissectorTable, PortNumber, read_capture};
use uast_core::{AttributeValue, NodeId, Tree, WireNode};

fn flows(name: &str) -> Vec<TcpFlow> {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let capture = read_capture(&bytes, &DissectorTable::standard()).expect("reads");
    TcpFlow::from_capture(&capture, &bytes)
}

fn all(tree: &Tree, wanted: WireNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| WireNode::from_type(tree.node(id).node_type) == Some(wanted))
        .collect()
}

fn int(tree: &Tree, id: NodeId, key: &str) -> Option<i64> {
    match tree.node(id).attribute(key)? {
        AttributeValue::Integer(value) => Some(*value),
        _ => None,
    }
}

#[test]
fn a_request_sent_out_of_order_and_again_reads_as_one_message() {
    let flows = flows("http-flow.pcap");
    assert_eq!(flows.len(), 2);
    let request = &flows[0];
    assert_eq!(
        request.key,
        FlowKey {
            source: "10.0.0.1".parse().unwrap(),
            source_port: PortNumber(40000),
            destination: "10.0.0.2".parse().unwrap(),
            destination_port: PortNumber(80),
        }
    );
    assert_eq!(flows[1].key, request.key.reversed());
    assert_eq!(
        request.stream,
        b"GET /index.html HTTP/1.1\r\nHost: a\r\n\r\n"
    );
    assert!(request.syn && request.fin && !request.reset);
    // Packet 5 carried packet 4's bytes again, unchanged.
    assert_eq!(request.retransmitted_bytes, 28);
    assert_eq!(request.conflicting_bytes, 0);
    assert_eq!(request.runs.len(), 1);
    assert_eq!(request.packets(0..request.stream.len()), [3, 4]);

    let tree = request.to_tree(&DissectorTable::standard()).expect("reads");
    let root = tree.body().expect("a flow");
    assert_eq!(
        WireNode::from_type(tree.node(root).node_type),
        Some(WireNode::Flow)
    );
    assert_eq!(int(&tree, root, "destination_port"), Some(80));
    let messages = all(&tree, WireNode::Message);
    assert_eq!(messages.len(), 1);
    assert_eq!(int(&tree, messages[0], "first_packet"), Some(3));
    assert_eq!(int(&tree, messages[0], "last_packet"), Some(4));

    let response = flows[1]
        .to_tree(&DissectorTable::standard())
        .expect("reads");
    let messages = all(&response, WireNode::Message);
    assert_eq!(messages.len(), 1);
    assert_eq!(int(&response, messages[0], "first_packet"), Some(6));
    assert_eq!(all(&response, WireNode::Body).len(), 1);
}

#[test]
fn a_lost_segment_splits_the_stream_and_a_changed_copy_is_counted() {
    let flows = flows("gap-flow.pcap");
    assert_eq!(flows.len(), 1);
    let flow = &flows[0];
    // Sequence numbers wrapped past zero; ten bytes never arrived.
    assert_eq!(flow.stream, b"0123456789KLMNOPQRST");
    assert_eq!(flow.runs.len(), 2);
    assert_eq!(flow.runs[1].stream, 10..20);
    assert_eq!(flow.runs[1].missing_before, 10);
    assert_eq!(flow.retransmitted_bytes, 5);
    assert_eq!(flow.conflicting_bytes, 4);
    assert!(!flow.syn);

    let tree = flow.to_tree(&DissectorTable::standard()).expect("reads");
    let flow = tree.body().expect("a flow");
    let runs = &tree.node(flow).children;
    assert_eq!(runs.len(), 2);
    assert_eq!(int(&tree, runs[1], "missing_before"), Some(10));
    assert_eq!(int(&tree, runs[1], "first_packet"), Some(1));
    assert_eq!(int(&tree, flow, "conflicting_bytes"), Some(4));
}
