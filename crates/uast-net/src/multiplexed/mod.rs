//! Multiplexed protocols: HTTP/2 with HPACK, QUIC, HTTP/3 with QPACK,
//! WebSocket and gRPC.
//!
//! HTTP/2 and HTTP/3 are versions of HTTP, so the HTTP reader reads them
//! when a unit is handed on as `http@2` or `http@3`, when an HTTP/1.1
//! connection upgrades, or when the client's preface opens the bytes.

mod codes;
mod grpc;
mod hpack;
mod http2;
mod http3;
mod literal;
mod owed;
mod packet_kind;
mod qpack;
mod quic;
mod tables;
mod websocket;

#[cfg(test)]
mod tests;

pub use grpc::Grpc;
pub use quic::Quic;
pub use websocket::WebSocket;

pub(crate) use http2::{Http2, PREFACE};
pub(crate) use http3::read as http3;

use crate::DissectorTable;

/// Registers the multiplexed protocols' own readers; HTTP/2 and HTTP/3 are
/// read by HTTP's.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(Grpc);
    table.register(Quic);
    table.register(WebSocket);
}
