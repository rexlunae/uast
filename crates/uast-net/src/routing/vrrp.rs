use super::{checksum, header_v4};
use crate::address::{hex, ipv6};
use crate::internet::bits;
use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// VRRP version 2 (RFC 3768) and 3 (RFC 9568): the version and type, the
/// virtual router, priority and address count, version 2's authentication
/// type and interval in seconds or version 3's interval in centiseconds,
/// the checksum, the virtual addresses — IPv4, or IPv6 for version 3 when
/// the length says so — and version 2's eight bytes of authentication
/// data. Version 2's checksum covers the message; version 3's adds the IP
/// pseudo-header.
pub struct Vrrp;

/// VRRP's IP protocol number.
const PROTOCOL: u8 = 112;

impl Dissector for Vrrp {
    fn protocol(&self) -> GrammarName {
        "vrrp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let first = unit.u8(0)?;
        let version = first >> 4;
        if !matches!(version, 2 | 3) || first & 0x0F != 1 {
            return Err(NetError::Malformed(format!(
                "VRRP version {version} type {}",
                first & 0x0F
            )));
        }
        unit.packed(
            "version_type",
            0..1,
            &[("version", bits(0, 4)), ("type", bits(4, 4))],
        )?;
        unit.field("virtual_router_id", 1..2, unit.u8(1)?)?;
        unit.field("priority", 2..3, unit.u8(2)?)?;
        let count = usize::from(unit.u8(3)?);
        unit.field("count_ip_addresses", 3..4, count as u64)?;
        if version == 2 {
            unit.field("auth_type", 4..5, unit.u8(4)?)?;
            unit.field("advertisement_interval", 5..6, unit.u8(5)?)?;
        } else {
            unit.packed(
                "interval",
                4..6,
                &[
                    ("reserved", bits(0, 4)),
                    ("max_advertisement_interval", bits(4, 12)),
                ],
            )?;
        }
        unit.field("checksum", 6..8, unit.u16(6)?)?;
        let width = if version == 3 && unit.len() == 8 + count * 16 {
            16
        } else {
            4
        };
        let end = 8 + count * width;
        unit.slice(8..end)?;
        for at in (8..end).step_by(width) {
            if width == 16 {
                let text = ipv6(unit.slice(at..at + 16)?).expect("16 bytes");
                unit.field("ip_address", at..at + 16, text)?;
            } else {
                header_v4(unit, "ip_address", at)?;
            }
        }
        let mut stop = end;
        if version == 2 && unit.len() >= end + 8 {
            stop = end + 8;
            unit.field(
                "authentication_data",
                end..stop,
                hex(unit.slice(end..stop)?),
            )?;
        }
        checksum(unit, PROTOCOL, 0..stop, version == 3)?;
        if stop < unit.len() {
            let rest = stop..unit.len();
            unit.trailer("extra", rest.clone(), hex(unit.slice(rest)?))?;
        }
        Ok(Handoff::none())
    }
}
