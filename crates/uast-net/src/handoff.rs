use crate::{Demux, Next, PayloadReason};
use std::ops::Range;

/// What a dissector hands on after reading its unit's header: where the
/// payload is, and either what protocol it is written in or why it is opaque.
///
/// Ranges are offsets within the unit. Bytes after the payload (Ethernet
/// padding, a frame check sequence) are fields the dissector writes with
/// [`UnitWriter::trailer`](crate::UnitWriter::trailer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handoff {
    /// The payload's bytes within the unit; empty when there is none.
    pub payload: Range<usize>,
    /// What the payload is.
    pub next: Next,
}

impl Handoff {
    /// A payload the table should read as the protocol `demux` names.
    pub fn to(payload: Range<usize>, demux: Demux) -> Self {
        Self {
            payload,
            next: Next::Protocol(demux),
        }
    }

    /// A payload that stays bytes.
    pub fn opaque(payload: Range<usize>, reason: PayloadReason) -> Self {
        Self {
            payload,
            next: Next::Opaque(reason),
        }
    }

    /// A unit that carries no payload.
    pub fn none() -> Self {
        Self::opaque(0..0, PayloadReason::Data)
    }
}
