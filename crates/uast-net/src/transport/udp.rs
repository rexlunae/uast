use crate::{
    Demux, Dissector, Handoff, NetError, PortNumber, Transport, UnitWriter, internet_checksum,
};
use uast_core::GrammarName;

/// UDP (RFC 768) and UDP-Lite (RFC 3828), which share eight bytes: ports, a
/// length — for UDP-Lite, how much of the datagram the checksum covers — and
/// a checksum. The data is read as the protocol its ports name.
///
/// A UDP checksum of zero over IPv4 means none was sent. Otherwise the
/// checksum covers a pseudo-header from the IP packet; when that is there
/// and the covered bytes are whole, its verdict is `checksum_valid`.
pub struct Udp {
    lite: bool,
}

impl Udp {
    /// UDP.
    pub const UDP: Self = Self { lite: false };
    /// UDP-Lite.
    pub const LITE: Self = Self { lite: true };
}

impl Dissector for Udp {
    fn protocol(&self) -> GrammarName {
        if self.lite { "udp-lite" } else { "udp" }
            .parse()
            .expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let source = PortNumber(unit.u16(0)?);
        let destination = PortNumber(unit.u16(2)?);
        unit.field("source_port", 0..2, source.0)?;
        unit.field("destination_port", 2..4, destination.0)?;
        let stated = usize::from(unit.u16(4)?);
        let checksum = unit.u16(6)?;
        let (end, covered, protocol) = if self.lite {
            unit.field("checksum_coverage", 4..6, stated as u64)?;
            let whole = unit.endpoints().map_or(unit.len(), |at| at.length);
            if stated != 0 && stated < 8 {
                return Err(NetError::Malformed(format!(
                    "UDP-Lite coverage {stated} is under its header"
                )));
            }
            if stated > whole {
                return Err(NetError::Malformed(format!(
                    "UDP-Lite coverage {stated} is past its {whole}-byte datagram"
                )));
            }
            let covered = if stated == 0 { whole } else { stated };
            (unit.len(), covered, 136)
        } else {
            unit.field("length", 4..6, stated as u64)?;
            // Over an IPv6 jumbogram (RFC 2675), a length of zero means the
            // datagram is as long as IP says.
            let jumbo = unit
                .endpoints()
                .filter(|at| stated == 0 && at.source.is_ipv6() && at.length > 0xFFFF);
            let stated = jumbo.map_or(stated, |at| at.length);
            if stated < 8 {
                return Err(NetError::Malformed(format!(
                    "UDP length {stated} is under its header"
                )));
            }
            if stated < unit.len() {
                unit.trailer("padding", stated..unit.len(), 0u8)?;
            }
            (stated.min(unit.len()), stated, 17)
        };
        unit.field("checksum", 6..8, checksum)?;
        if let Some(endpoints) = unit.endpoints() {
            let absent = !self.lite && checksum == 0 && endpoints.source.is_ipv4();
            if !absent && covered <= unit.len() {
                let length = if self.lite { endpoints.length } else { covered };
                let pseudo = endpoints.pseudo_header(protocol, length);
                let bytes = unit.slice(0..covered)?;
                unit.attribute("checksum_valid", internet_checksum(&[&pseudo, bytes]) == 0);
            }
        }
        Ok(Handoff::to(
            8..end,
            Demux::Ports {
                transport: Transport::Udp,
                source,
                destination,
            },
        ))
    }
}
