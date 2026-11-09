//! Conversations: TCP's bytes put back in order per direction, so the
//! protocol above can be read over the stream rather than per segment.

mod connection;
mod flow_key;
mod flow_piece;
mod flow_run;
mod segments;
mod tcp_flow;
mod tcp_segment;

#[cfg(test)]
mod tests;

use connection::Connection;
pub use flow_key::FlowKey;
pub use flow_piece::FlowPiece;
pub use flow_run::FlowRun;
pub use tcp_flow::TcpFlow;
pub(crate) use tcp_segment::TcpSegment;
