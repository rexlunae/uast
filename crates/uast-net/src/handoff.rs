use crate::{Demux, Endpoints, Next, PayloadReason};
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
    /// The addresses the payload's checksum covers, when this unit is the IP
    /// packet that holds them; otherwise the payload inherits the carrier's.
    pub endpoints: Option<Endpoints>,
}

impl Handoff {
    /// A payload the table should read as the protocol `demux` names.
    pub fn to(payload: Range<usize>, demux: Demux) -> Self {
        Self {
            payload,
            next: Next::Protocol(demux),
            endpoints: None,
        }
    }

    /// A payload that stays bytes.
    pub fn opaque(payload: Range<usize>, reason: PayloadReason) -> Self {
        Self {
            payload,
            next: Next::Opaque(reason),
            endpoints: None,
        }
    }

    /// The same handoff, naming the addresses the payload's checksum covers.
    pub fn between(mut self, endpoints: Endpoints) -> Self {
        self.endpoints = Some(endpoints);
        self
    }

    /// A unit that carries no payload.
    pub fn none() -> Self {
        Self::opaque(0..0, PayloadReason::Data)
    }
}
