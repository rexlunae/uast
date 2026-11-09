use crate::address::{hex, ipv4};
use crate::internet::bits;
use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// NTP versions 1 to 4 (RFC 5905) and SNTP (RFC 4330), which shares its
/// packet: leap indicator, version and mode packed in a byte, the stratum,
/// poll interval and precision, root delay and dispersion, a reference id,
/// and four 64-bit timestamps; then, in version 4, extension fields, and a
/// key id and digest when the packet is authenticated.
///
/// A stratum 1 server's reference id is four ASCII characters naming its
/// clock; a higher stratum's is the address of the server it follows.
/// Control (mode 6) and private (mode 7) messages are another format and stay
/// hex after their first byte.
pub struct Ntp {
    name: GrammarName,
}

impl Ntp {
    /// NTP and SNTP.
    pub fn all() -> [Self; 2] {
        ["ntp", "sntp"].map(|name| Self {
            name: name.parse().expect("listed"),
        })
    }
}

impl Dissector for Ntp {
    fn protocol(&self) -> GrammarName {
        self.name
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, first) = unit.packed(
            "li_vn_mode",
            0..1,
            &[
                ("leap", bits(0, 2)),
                ("version", bits(2, 3)),
                ("mode", bits(5, 3)),
            ],
        )?;
        let version = (first >> 3) & 7;
        let mode = first & 7;
        if !(1..=4).contains(&version) {
            return Err(NetError::Malformed(format!("NTP version {version}")));
        }
        if mode >= 6 {
            let rest = 1..unit.len();
            unit.field("control", rest.clone(), hex(unit.slice(rest)?))?;
            return Ok(Handoff::none());
        }
        let stratum = unit.u8(1)?;
        unit.field("stratum", 1..2, stratum)?;
        // Both are signed powers of two seconds: a precision of -20 is about a
        // microsecond.
        unit.field("poll", 2..3, unit.u8(2)? as i8)?;
        unit.field("precision", 3..4, unit.u8(3)? as i8)?;
        unit.field("root_delay", 4..8, unit.u32(4)?)?;
        unit.field("root_dispersion", 8..12, unit.u32(8)?)?;
        let reference = unit.slice(12..16)?;
        let id = if stratum <= 1 {
            String::from_utf8_lossy(reference)
                .trim_end_matches('\0')
                .to_string()
        } else {
            ipv4(reference).expect("4 bytes")
        };
        unit.field("reference_id", 12..16, id)?;
        for (index, name) in ["reference", "origin", "receive", "transmit"]
            .into_iter()
            .enumerate()
        {
            let at = 16 + index * 8;
            unit.field(&format!("{name}_timestamp"), at..at + 8, unit.u64(at)?)?;
        }
        let mut at = 48;
        // Extension fields (RFC 7822) are a multiple of four bytes and at least
        // 16, or 28 for the last one when no MAC follows, which tells a short
        // extension from a MAC. A MAC is a key id and a 16- or 20-byte digest,
        // or a key id alone for a crypto-NAK. A field is read as an extension
        // only when what follows it is still a whole packet tail: nothing, a
        // MAC, or room for another extension.
        while unit.len() - at >= 16 {
            let kind = unit.u16(at)?;
            let length = usize::from(unit.u16(at + 2)?);
            let fits = length >= 16 && length % 4 == 0 && at + length <= unit.len();
            let tail = match unit.len().saturating_sub(at + length) {
                0 => length >= 28,
                after => after == 4 || after >= 16,
            };
            if !fits || !tail {
                break;
            }
            let mut fields = vec![
                unit.make_field("type", at..at + 2, kind)?,
                unit.make_field("length", at + 2..at + 4, length as u64)?,
            ];
            let value = at + 4..at + length;
            fields.push(unit.make_field("value", value.clone(), hex(unit.slice(value)?))?);
            unit.option(kind, at..at + length, &fields)?;
            at += length;
        }
        if at < unit.len() {
            unit.field("key_id", at..at + 4, unit.u32(at)?)?;
            let digest = at + 4..unit.len();
            unit.field("digest", digest.clone(), hex(unit.slice(digest)?))?;
        }
        Ok(Handoff::none())
    }
}
