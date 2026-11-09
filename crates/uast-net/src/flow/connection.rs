use super::{FlowKey, TcpSegment};

/// One direction of one connection while segments are sorted into
/// connections: the sequence space it has covered, from `low` up to `next`,
/// the number it expects next.
pub(super) struct Connection {
    pub(super) key: FlowKey,
    /// The SYN's sequence number, when one was seen.
    pub(super) syn: Option<u32>,
    pub(super) low: u32,
    pub(super) next: u32,
    pub(super) segments: Vec<TcpSegment>,
}

impl Connection {
    /// How far a segment starting at `sequence` is from fitting: 0 when it
    /// is the one expected next, 1 when it falls in space already covered (a
    /// retransmission), and otherwise one more than its distance from the
    /// nearer edge. Sequence numbers wrap.
    pub(super) fn distance(&self, sequence: u32) -> u64 {
        if sequence == self.next {
            return 0;
        }
        if sequence.wrapping_sub(self.low) < self.next.wrapping_sub(self.low) {
            return 1;
        }
        let from = |edge: u32| u64::from((sequence.wrapping_sub(edge) as i32).unsigned_abs());
        1 + from(self.low).min(from(self.next))
    }

    /// Takes in a segment, widening the space covered: a SYN and a FIN each
    /// take one sequence number, and data one per byte.
    pub(super) fn add(&mut self, segment: TcpSegment) {
        let used = u32::from(segment.syn)
            + u32::from(segment.fin)
            + u32::try_from(segment.data.len()).unwrap_or(u32::MAX);
        let end = segment.sequence.wrapping_add(used);
        if segment.syn {
            self.syn = Some(segment.sequence);
        }
        if (segment.sequence.wrapping_sub(self.low) as i32) < 0 {
            self.low = segment.sequence;
        }
        if (end.wrapping_sub(self.next) as i32) > 0 {
            self.next = end;
        }
        self.segments.push(segment);
    }
}
