//! Conversations built with scapy and followed with `tshark -z follow,tcp`.

use super::tcp_flow::conversations;
use super::{FlowKey, TcpFlow, TcpSegment};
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

fn key(source_port: u16) -> FlowKey {
    FlowKey {
        source: "10.0.0.1".parse().unwrap(),
        source_port: PortNumber(source_port),
        destination: "10.0.0.2".parse().unwrap(),
        destination_port: PortNumber(80),
    }
}

/// A segment of `key(40000)` at `sequence`, carrying `data` of the capture.
fn segment(packet: usize, sequence: u32, syn: bool, data: std::ops::Range<usize>) -> TcpSegment {
    TcpSegment {
        key: key(40000),
        packet,
        sequence,
        syn,
        fin: false,
        reset: false,
        data,
    }
}

#[test]
fn with_no_syn_the_earliest_data_starts_the_stream() {
    // WORLD at 105 is seen first, HELLO at 100 after it.
    let bytes = b"WORLDHELLO";
    let flow = TcpFlow::reassemble(
        key(40000),
        &[segment(0, 105, false, 0..5), segment(1, 100, false, 5..10)],
        bytes,
    );
    assert_eq!(flow.stream, b"HELLOWORLD");
    assert_eq!(flow.runs.len(), 1);
}

#[test]
fn sequence_numbers_unwrap_past_two_and_four_gibibytes() {
    // A SYN just below the wrap, then a byte every 1.75 GiB: past 2 GiB,
    // past the 32-bit wrap, and past 6 GiB.
    let start = 0xFFFF_FFF0u32;
    let step = 0x7000_0000u32;
    let mut segments = vec![segment(0, start, true, 0..0)];
    for index in 0..4u32 {
        let sequence = start.wrapping_add(1).wrapping_add(step.wrapping_mul(index));
        segments.push(segment(
            1 + index as usize,
            sequence,
            false,
            index as usize..index as usize + 1,
        ));
    }
    let flow = TcpFlow::reassemble(key(40000), &segments, b"ABCD");
    assert_eq!(flow.stream, b"ABCD");
    let missing: Vec<u64> = flow.runs.iter().map(|run| run.missing_before).collect();
    let gap = u64::from(step) - 1;
    assert_eq!(missing, [0, gap, gap, gap]);
}

#[test]
fn a_long_in_order_stream_reassembles_in_linear_time() {
    // Each segment overlaps nothing; with every earlier stretch scanned per
    // segment this would take minutes.
    let count = 200_000;
    let bytes = vec![b'x'; count];
    let segments: Vec<TcpSegment> = (0..count)
        .map(|index| segment(index, 1000 + index as u32, false, index..index + 1))
        .collect();
    let flow = TcpFlow::reassemble(key(40000), &segments, &bytes);
    assert_eq!(flow.stream.len(), count);
    assert_eq!(flow.retransmitted_bytes, 0);
}

#[test]
fn a_reused_port_pair_is_a_new_conversation_at_each_new_syn() {
    let first = segment(0, 1000, true, 0..0);
    let again = segment(1, 1000, true, 0..0);
    let data = segment(2, 1001, false, 0..3);
    let second = segment(3, 9000, true, 0..0);
    let more = segment(4, 9001, false, 3..6);
    let grouped = conversations(vec![first, again, data, second, more]);
    let packets: Vec<Vec<usize>> = grouped
        .iter()
        .map(|(_, segments)| segments.iter().map(|segment| segment.packet).collect())
        .collect();
    // A SYN sent again stays in its connection; a new one starts another.
    assert_eq!(packets, [vec![0, 1, 2], vec![3, 4]]);
}

#[test]
fn a_late_copy_from_an_earlier_connection_goes_back_to_it() {
    // OLD at 10001 on the first connection, which resets; a new one opens
    // at 1000 and carries NEW; then OLD arrives again, late.
    let old = segment(0, 10001, false, 0..3);
    let reopen = segment(1, 1000, true, 0..0);
    let new = segment(2, 1001, false, 3..6);
    let late = segment(3, 10001, false, 0..3);
    let grouped = conversations(vec![old, reopen, new, late]);
    let packets: Vec<Vec<usize>> = grouped
        .iter()
        .map(|(_, segments)| segments.iter().map(|segment| segment.packet).collect())
        .collect();
    assert_eq!(packets, [vec![0, 3], vec![1, 2]]);
}

#[test]
fn a_new_connection_keeps_its_full_sized_segments() {
    // The earlier connection's last segment starts at 2000; the new one
    // opens at 1000 and sends 1460 bytes at 1001, then more at 2461, which
    // is nearer 2000 than 1001 but is exactly what the new one expects.
    let earlier = segment(0, 2000, false, 0..10);
    let open = segment(1, 1000, true, 0..0);
    let first = segment(2, 1001, false, 0..1460);
    let second = segment(3, 2461, false, 0..10);
    let grouped = conversations(vec![earlier, open, first, second]);
    let packets: Vec<Vec<usize>> = grouped
        .iter()
        .map(|(_, segments)| segments.iter().map(|segment| segment.packet).collect())
        .collect();
    assert_eq!(packets, [vec![0], vec![1, 2, 3]]);
}
