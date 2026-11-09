use super::name;
use crate::{
    BitRange, Demux, Dissector, Handoff, IpProtocolNumber, NetError, UnitWriter, internet_checksum,
};
use uast_core::GrammarName;

/// IPv4-shaped: a packed version and length, a protocol, and a checksum.
pub(super) struct Ip;

impl Dissector for Ip {
    fn protocol(&self) -> GrammarName {
        name("ipv4")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, word) = unit.packed(
            "version_ihl",
            0..1,
            &[
                ("version", BitRange::new(0, 4).unwrap()),
                ("ihl", BitRange::new(4, 4).unwrap()),
            ],
        )?;
        if word >> 4 != 4 {
            return Err(NetError::Malformed(format!("version {}", word >> 4)));
        }
        let protocol = unit.u8(1)?;
        unit.field("protocol", 1..2, protocol)?;
        unit.field("checksum", 2..4, unit.u16(2)?)?;
        let header = unit.slice(0..4)?;
        unit.attribute("checksum_valid", internet_checksum(&[header]) == 0);
        Ok(Handoff::to(
            4..unit.len(),
            Demux::IpProtocol(IpProtocolNumber(protocol)),
        ))
    }
}
