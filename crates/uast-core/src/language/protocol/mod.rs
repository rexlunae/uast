//! Network protocols as artificial languages: their identity and catalog.

mod byte_order_rule;
mod catalog;
// The main type lives in a file beside its siblings, as `language/language.rs` does.
#[allow(clippy::module_inception)]
mod protocol;
mod protocol_layer;
mod protocol_revision;
mod protocol_status;
mod wire_encoding;

#[cfg(test)]
mod tests;

pub use byte_order_rule::ByteOrderRule;
pub use protocol::Protocol;
pub use protocol_layer::ProtocolLayer;
pub use protocol_revision::ProtocolRevision;
pub use protocol_status::ProtocolStatus;
pub use wire_encoding::WireEncoding;
