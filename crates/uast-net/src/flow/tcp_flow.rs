use super::segments::tcp_segments;
use super::{FlowKey, FlowPiece, FlowRun, TcpSegment};
use crate::{Demux, DissectorTable, NetError, Next, Transport};
use std::collections::BTreeMap;
use std::ops::Range;
use uast_core::{AttributeValue, ByteOrder, NodeId, NodeType, Span, Tree, TreeBuilder, WireNode};

/// One direction of a TCP conversation, reassembled from a capture: its
/// bytes in sequence order, which packet each came from, and what the
/// capture lost or carried twice.
///
/// A segment carried again (a retransmission) adds nothing: the first copy
/// of each byte is the one kept, and copies that differ from it are counted
/// as `conflicting_bytes`. A gap in the sequence numbers splits the stream
/// into runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcpFlow {
    /// Who sends these bytes, and to whom.
    pub key: FlowKey,
    /// The bytes, in sequence order, without the ones the capture lost.
    pub stream: Vec<u8>,
    /// Where each stretch of the stream came from, in stream order.
    pub pieces: Vec<FlowPiece>,
    /// The stream's stretches with nothing missing.
    pub runs: Vec<FlowRun>,
    /// Whether the capture saw this direction open (SYN).
    pub syn: bool,
    /// Whether it saw this direction close (FIN).
    pub fin: bool,
    /// Whether it saw this direction reset (RST).
    pub reset: bool,
    /// Bytes carried more than once.
    pub retransmitted_bytes: u64,
    /// Of those, bytes whose later copy differed from the first.
    pub conflicting_bytes: u64,
}

impl TcpFlow {
    /// Every direction of every TCP conversation in a capture that the table
    /// read into `capture` from `bytes`, in the order each was first seen.
    ///
    /// A SYN with a new initial sequence number on a direction already seen
    /// opens a new conversation over the same endpoints, so a reused port
    /// pair gives one flow per connection.
    pub fn from_capture(capture: &Tree, bytes: &[u8]) -> Vec<Self> {
        conversations(tcp_segments(capture))
            .into_iter()
            .map(|(key, segments)| Self::reassemble(key, &segments, bytes))
            .collect()
    }

    pub(super) fn reassemble(key: FlowKey, segments: &[TcpSegment], bytes: &[u8]) -> Self {
        // Sequence numbers wrap every 4 GiB. Each is unwrapped against the
        // one before it, which is never 2 GiB away, into a position that
        // starts 4 GiB up so that earlier data stays above zero.
        let mut previous: Option<(u32, u64)> = None;
        let positions: Vec<u64> = segments
            .iter()
            .map(|segment| {
                let first = segment.sequence.wrapping_add(u32::from(segment.syn));
                let position = match previous {
                    None => 1 << 32,
                    Some((sequence, position)) => position
                        .checked_add_signed(i64::from(first.wrapping_sub(sequence) as i32))
                        .unwrap_or(0),
                };
                previous = Some((first, position));
                position
            })
            .collect();
        // The stream starts after the SYN, or with no SYN at the earliest
        // data seen, wherever in the capture it came.
        let origin = segments
            .iter()
            .zip(&positions)
            .find(|(segment, _)| segment.syn)
            .map(|(_, &position)| position)
            .or_else(|| {
                segments
                    .iter()
                    .zip(&positions)
                    .filter(|(segment, _)| !segment.data.is_empty())
                    .map(|(_, &position)| position)
                    .min()
            })
            .unwrap_or(0);
        // What is held so far: stretches that do not overlap, by where they
        // start, each with its end, packet and place in the capture.
        let mut accepted: BTreeMap<u64, (u64, usize, usize)> = BTreeMap::new();
        let mut retransmitted_bytes = 0;
        let mut conflicting_bytes = 0;
        for (segment, &position) in segments.iter().zip(&positions) {
            let data = &bytes[segment.data.clone()];
            // Bytes from before the SYN cannot be placed.
            let skip = usize::try_from(origin.saturating_sub(position))
                .unwrap_or(usize::MAX)
                .min(data.len());
            let mut start = position.saturating_sub(origin);
            let end = start + (data.len() - skip) as u64;
            if end <= start {
                continue;
            }
            let mut capture = segment.data.start + skip;
            // The stretch that starts at or before this one, and those that
            // start inside it, are all that can overlap it.
            let overlapping: Vec<(u64, (u64, usize, usize))> = accepted
                .range(..=start)
                .next_back()
                .into_iter()
                .chain(accepted.range(start + 1..end))
                .map(|(&from, &held)| (from, held))
                .collect();
            let mut fresh = Vec::new();
            for (held_start, (held_end, _, held_capture)) in overlapping {
                if held_end <= start || held_start >= end {
                    continue;
                }
                if held_start > start {
                    fresh.push((start, held_start, capture));
                }
                let overlap_start = start.max(held_start);
                let overlap_end = end.min(held_end);
                retransmitted_bytes += overlap_end - overlap_start;
                let ours = &bytes[capture + (overlap_start - start) as usize..]
                    [..(overlap_end - overlap_start) as usize];
                let theirs = &bytes[held_capture + (overlap_start - held_start) as usize..]
                    [..(overlap_end - overlap_start) as usize];
                conflicting_bytes += ours.iter().zip(theirs).filter(|(a, b)| a != b).count() as u64;
                capture += (overlap_end - start) as usize;
                start = overlap_end;
            }
            if start < end {
                fresh.push((start, end, capture));
            }
            for (from, to, at) in fresh {
                accepted.insert(from, (to, segment.packet, at));
            }
        }

        let mut stream = Vec::new();
        let mut pieces = Vec::new();
        let mut runs: Vec<FlowRun> = Vec::new();
        let mut expected = 0;
        for (from, (to, packet, at)) in accepted {
            let len = (to - from) as usize;
            let here = stream.len();
            if from > expected || runs.is_empty() {
                runs.push(FlowRun {
                    stream: here..here,
                    missing_before: from - expected,
                });
            }
            stream.extend_from_slice(&bytes[at..at + len]);
            pieces.push(FlowPiece {
                packet,
                stream: here..here + len,
                capture: at..at + len,
            });
            runs.last_mut().expect("a run").stream.end = here + len;
            expected = to;
        }
        Self {
            key,
            stream,
            pieces,
            runs,
            syn: segments.iter().any(|segment| segment.syn),
            fin: segments.iter().any(|segment| segment.fin),
            reset: segments.iter().any(|segment| segment.reset),
            retransmitted_bytes,
            conflicting_bytes,
        }
    }

    /// The packets that carried any of `stream`'s bytes, in capture order.
    pub fn packets(&self, stream: Range<usize>) -> Vec<usize> {
        let mut packets: Vec<usize> = self
            .pieces
            .iter()
            .filter(|piece| piece.stream.start < stream.end && stream.start < piece.stream.end)
            .map(|piece| piece.packet)
            .collect();
        packets.sort_unstable();
        packets.dedup();
        packets
    }

    /// The flow as a tree whose spans are offsets into [`TcpFlow::stream`]:
    /// a `Flow` node naming its endpoints, holding each run read as the
    /// protocol its ports name. Each run, and each unit and message in it,
    /// says which packets its bytes came from (`first_packet`,
    /// `last_packet`).
    pub fn to_tree(&self, table: &DissectorTable) -> Result<Tree, NetError> {
        let mut builder = TreeBuilder::new();
        let next = Next::Protocol(Demux::Ports {
            transport: Transport::Tcp,
            source: self.key.source_port,
            destination: self.key.destination_port,
        });
        let mut children = Vec::with_capacity(self.runs.len());
        for run in &self.runs {
            let mut scratch = TreeBuilder::new();
            let node = table.payload(
                &mut scratch,
                &next,
                &self.stream[run.stream.clone()],
                run.stream.start as u64,
                ByteOrder::Big,
                0,
            )?;
            let span = scratch.span_of(node).expect("just pushed");
            let wrapper = scratch.push(NodeType::ROOT, span, Vec::new(), &[node])?;
            let read = scratch.finish(wrapper)?;
            children.push(self.copy(&mut builder, &read, run)?);
        }
        let attributes = vec![
            text("source", self.key.source.to_string()),
            int("source_port", self.key.source_port.0.into()),
            text("destination", self.key.destination.to_string()),
            int("destination_port", self.key.destination_port.0.into()),
            text("transport", "tcp".to_string()),
            flag("syn", self.syn),
            flag("fin", self.fin),
            flag("reset", self.reset),
            int("packets", self.packets(0..self.stream.len()).len() as i64),
            int("retransmitted_bytes", self.retransmitted_bytes as i64),
            int("conflicting_bytes", self.conflicting_bytes as i64),
        ];
        let whole = Span::new(0, self.stream.len() as u64).expect("ordered");
        let flow = builder.push(WireNode::Flow.node_type(), whole, attributes, &children)?;
        let root = builder.push(NodeType::ROOT, whole, Vec::new(), &[flow])?;
        Ok(builder.finish(root)?)
    }

    /// Copies a run's tree into `builder`, adding to the run and to each
    /// message the packets its bytes came from.
    fn copy(
        &self,
        builder: &mut TreeBuilder,
        read: &Tree,
        run: &FlowRun,
    ) -> Result<NodeId, NetError> {
        let offset = builder.len() as u32;
        let body = read.body().expect("a checked tree has a body");
        let mut order = read.pre_order_ids();
        order.retain(|&id| id != read.root());
        order.sort_unstable();
        let mut last = None;
        for id in order {
            let node = read.node(id);
            let mut attributes: Vec<(String, AttributeValue)> = node
                .attributes
                .iter()
                .map(|(key, value)| {
                    let value = match value {
                        AttributeValue::NodeRef(target) => {
                            AttributeValue::NodeRef(NodeId::new(target.index() + offset))
                        }
                        other => other.clone(),
                    };
                    (key.clone(), value)
                })
                .collect();
            let is_run = id == body;
            let kind = WireNode::from_type(node.node_type);
            if is_run || matches!(kind, Some(WireNode::Unit | WireNode::Message)) {
                let span = node.span.start as usize..node.span.end as usize;
                let packets = self.packets(span);
                if let (Some(first), Some(last)) = (packets.first(), packets.last()) {
                    attributes.push(int("first_packet", *first as i64));
                    attributes.push(int("last_packet", *last as i64));
                }
            }
            if is_run && run.missing_before > 0 {
                attributes.push(int("missing_before", run.missing_before as i64));
            }
            let children: Vec<NodeId> = node
                .children
                .iter()
                .map(|child| NodeId::new(child.index() + offset))
                .collect();
            let copied = builder.push(node.node_type, node.span, attributes, &children)?;
            debug_assert_eq!(copied.index(), id.index() + offset);
            if is_run {
                last = Some(copied);
            }
        }
        Ok(last.expect("the run's root"))
    }
}

/// Segments grouped by direction and connection, in the order each was
/// first seen. A SYN with a new initial sequence number on a direction
/// already seen opens a new connection, and a SYN sent again does not. Any
/// other segment joins the connection on its direction whose sequence
/// numbers it is nearest, so a late copy from an earlier connection over the
/// same ports goes back to it.
pub(super) fn conversations(segments: Vec<TcpSegment>) -> Vec<(FlowKey, Vec<TcpSegment>)> {
    // Each connection: its direction, its SYN's sequence number, the last
    // sequence number seen, and its segments.
    let mut flows: Vec<(FlowKey, Option<u32>, u32, Vec<TcpSegment>)> = Vec::new();
    for segment in segments {
        let at = if segment.syn {
            flows
                .iter()
                .rposition(|flow| flow.0 == segment.key)
                .filter(|&at| flows[at].1 == Some(segment.sequence))
        } else {
            flows
                .iter()
                .enumerate()
                .filter(|(_, flow)| flow.0 == segment.key)
                .min_by_key(|(at, flow)| {
                    // Nearest first; among equals, the latest.
                    let distance = (segment.sequence.wrapping_sub(flow.2) as i32).unsigned_abs();
                    (distance, usize::MAX - at)
                })
                .map(|(at, _)| at)
        };
        let at = at.unwrap_or_else(|| {
            flows.push((segment.key, None, segment.sequence, Vec::new()));
            flows.len() - 1
        });
        let flow = &mut flows[at];
        if segment.syn {
            flow.1 = Some(segment.sequence);
        }
        flow.2 = segment.sequence;
        flow.3.push(segment);
    }
    flows
        .into_iter()
        .map(|(key, _, _, segments)| (key, segments))
        .collect()
}

fn text(key: &str, value: String) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Text(value))
}

fn int(key: &str, value: i64) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Integer(value))
}

fn flag(key: &str, value: bool) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Flag(value))
}
