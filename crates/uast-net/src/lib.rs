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

pub mod abnf;
pub mod address;
pub mod application;
pub mod asn1;
mod bit_range;
mod coverage;
mod demux;
mod dissector;
mod dissector_table;
mod endpoints;
mod ether_type;
mod field_value;
pub mod flow;
mod handoff;
pub mod industrial;
pub mod internet;
mod internet_checksum;
mod ip_field;
mod ip_protocol_number;
pub mod legacy;
pub mod link;
mod link_type;
pub mod media;
pub mod messaging;
pub mod multiplexed;
mod net_error;
mod next;
mod payload_reason;
mod pcap_capture;
mod pcap_record;
mod pcapng_block;
mod pcapng_block_kind;
mod pcapng_capture;
mod pcapng_interface;
mod pcapng_interface_id;
mod pcapng_section;
mod port_number;
mod port_transports;
mod read_capture;
pub mod remote;
pub mod routing;
pub mod secure;
mod snoop_capture;
mod snoop_datalink;
mod snoop_record;
mod tcp_field;
pub mod text;
mod time_resolution;
pub mod transport;
pub mod tunnel;
mod unit_parts;
mod unit_writer;
mod wire;

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;

pub use bit_range::BitRange;
pub use coverage::uncovered;
pub use demux::Demux;
pub use dissector::Dissector;
pub use dissector_table::DissectorTable;
pub use endpoints::Endpoints;
pub use ether_type::EtherType;
pub use field_value::FieldValue;
pub use flow::{FlowKey, FlowPiece, FlowRun, TcpFlow};
pub use handoff::Handoff;
pub use internet_checksum::internet_checksum;
pub use ip_protocol_number::IpProtocolNumber;
pub use link_type::LinkType;
pub use net_error::NetError;
pub use next::Next;
pub use payload_reason::PayloadReason;
pub use pcap_capture::PcapCapture;
pub use pcap_record::PcapRecord;
pub use pcapng_block::PcapngBlock;
pub use pcapng_block_kind::PcapngBlockKind;
pub use pcapng_capture::PcapngCapture;
pub use pcapng_interface::PcapngInterface;
pub use pcapng_interface_id::PcapngInterfaceId;
pub use pcapng_section::PcapngSection;
pub use port_number::PortNumber;
pub use read_capture::read_capture;
pub use snoop_capture::SnoopCapture;
pub use snoop_datalink::SnoopDatalink;
pub use snoop_record::SnoopRecord;
pub use time_resolution::TimeResolution;
pub use transport::Transport;
pub use unit_writer::UnitWriter;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
