//! Network protocols as trees: the wire dialect's readers.
//!
//! A message is read by a [`DissectorTable`]: the first protocol's
//! [`Dissector`] reads its header through a [`UnitWriter`] and hands back a
//! [`Handoff`] naming its payload's protocol by a registry value — an
//! [`EtherType`], an [`IpProtocolNumber`], a pair of [`PortNumber`]s, a
//! [`LinkType`] — and the table reads that payload with whatever reader it has
//! for the protocol, nesting units to the end of the message. Every unit is a
//! `wire` node whose `language` names its protocol (`code:tcp`), whose span
//! is the bytes it was read from, and whose fields say where they are down to
//! the bit.
//!
//! Byte order is part of each protocol's grammar ([`uast_core::ByteOrderRule`]):
//! reads use the order the grammar fixes, and a unit whose bytes declare their
//! own order says so with a `byte_order` attribute its nested units inherit.

mod bit_range;
mod coverage;
mod demux;
mod dissector;
mod dissector_table;
mod ether_type;
mod field_value;
mod handoff;
mod internet_checksum;
mod ip_protocol_number;
mod link_type;
mod net_error;
mod next;
mod payload_reason;
mod port_number;
mod port_transports;
mod transport;
mod unit_parts;
mod unit_writer;

#[cfg(test)]
mod tests;

pub use bit_range::BitRange;
pub use coverage::uncovered;
pub use demux::Demux;
pub use dissector::Dissector;
pub use dissector_table::DissectorTable;
pub use ether_type::EtherType;
pub use field_value::FieldValue;
pub use handoff::Handoff;
pub use internet_checksum::internet_checksum;
pub use ip_protocol_number::IpProtocolNumber;
pub use link_type::LinkType;
pub use net_error::NetError;
pub use next::Next;
pub use payload_reason::PayloadReason;
pub use port_number::PortNumber;
pub use transport::Transport;
pub use unit_writer::UnitWriter;
