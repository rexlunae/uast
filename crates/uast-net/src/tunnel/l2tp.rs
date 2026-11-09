use super::l2tp_avp::{avp, message_name};
use super::message;
use crate::internet::bits;
use crate::{Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// L2TP over UDP: version 2 (RFC 2661) and version 3 (RFC 3931); and,
/// with `ip`, L2TPv3 directly over IP (protocol 115).
///
/// The flags say which optional fields follow: a length, sequence numbers
/// and an offset. A control message (the T flag) is a message named by its
/// Message Type AVP, holding each attribute-value pair as an option; one
/// with no AVPs is a zero-length body acknowledgment, said by
/// `zero_length_body`. Version 2 names a
/// tunnel and a session, and its data messages carry PPP, handed on.
/// Version 3 names a control connection; its data messages begin with a
/// session id, and what follows (a cookie whose length was negotiated, then
/// the pseudowire) stays bytes. Over IP every packet begins with a session
/// id, and a session id of zero says a version 3 control message follows.
pub struct L2tp {
    /// Carried directly by IP rather than by UDP.
    pub ip: bool,
}

impl Dissector for L2tp {
    fn protocol(&self) -> GrammarName {
        let name = if self.ip { "l2tp-ip" } else { "l2tp" };
        name.parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut base = 0;
        if self.ip {
            let session = unit.u32(0)?;
            unit.field("session_id", 0..4, session)?;
            if session != 0 {
                return Ok(Handoff::opaque(4..unit.len(), PayloadReason::Undecoded));
            }
            base = 4;
        }
        let (_, flags) = unit.packed(
            "flags_version",
            base..base + 2,
            &[
                ("type", bits(0, 1)),
                ("length_present", bits(1, 1)),
                ("reserved1", bits(2, 2)),
                ("sequence_present", bits(4, 1)),
                ("reserved2", bits(5, 1)),
                ("offset_present", bits(6, 1)),
                ("priority", bits(7, 1)),
                ("reserved3", bits(8, 4)),
                ("version", bits(12, 4)),
            ],
        )?;
        let flag = |bit: u32| flags & (0x8000 >> bit) != 0;
        let control = flag(0);
        let version = flags & 0x0F;
        if version != 2 && version != 3 {
            return Err(NetError::Malformed(format!("L2TP version {version}")));
        }
        if self.ip && !(control && version == 3) {
            return Err(NetError::Malformed(
                "an L2TP message over IP with a zero session id that is no version 3 control message"
                    .into(),
            ));
        }
        if version == 3 && !control {
            unit.field("reserved", 2..4, unit.u16(2)?)?;
            unit.field("session_id", 4..8, unit.u32(4)?)?;
            return Ok(Handoff::opaque(8..unit.len(), PayloadReason::Undecoded));
        }
        if control && !(flag(1) && flag(4)) {
            return Err(NetError::Malformed(
                "an L2TP control message without its length and sequence numbers".into(),
            ));
        }
        let mut at = base + 2;
        let mut end = unit.len();
        if flag(1) {
            let length = usize::from(unit.u16(at)?);
            unit.field("length", at..at + 2, length as u64)?;
            // The length counts from the flags, after any session id.
            if length < 6 || base + length > unit.len() {
                return Err(NetError::Malformed(format!(
                    "an L2TP length of {length} in {} bytes",
                    unit.len()
                )));
            }
            end = base + length;
            at += 2;
        }
        if version == 3 {
            unit.field("control_connection_id", at..at + 4, unit.u32(at)?)?;
            at += 4;
        } else {
            unit.field("tunnel_id", at..at + 2, unit.u16(at)?)?;
            unit.field("session_id", at + 2..at + 4, unit.u16(at + 2)?)?;
            at += 4;
        }
        if flag(4) {
            unit.field("ns", at..at + 2, unit.u16(at)?)?;
            unit.field("nr", at + 2..at + 4, unit.u16(at + 2)?)?;
            at += 4;
        }
        if flag(6) && !control {
            let size = usize::from(unit.u16(at)?);
            unit.field("offset_size", at..at + 2, size as u64)?;
            at += 2;
            if size > 0 {
                unit.slice(at..at + size)?;
                unit.field("offset_pad", at..at + size, 0u8)?;
                at += size;
            }
        }
        if at > end {
            return Err(NetError::Malformed(format!(
                "an L2TP length of {} shorter than its {}-byte header",
                end - base,
                at - base
            )));
        }
        if end < unit.len() {
            unit.trailer("padding", end..unit.len(), 0u8)?;
        }
        if !control {
            return Ok(Handoff::to(
                at..end,
                Demux::Grammar("ppp".parse().expect("listed")),
            ));
        }
        let start = at;
        let mut avps = Vec::new();
        let mut kind = None;
        while at < end {
            let (node, next, message_type) = avp(unit, at, end)?;
            if avps.is_empty() {
                kind = message_type;
            }
            avps.push(node);
            at = next;
        }
        if avps.is_empty() {
            // An acknowledgment with nothing in it: the header is all there is.
            unit.attribute("zero_length_body", true);
        } else {
            let name = kind.and_then(message_name).unwrap_or("control_message");
            let msg = message(unit, name, "code:l2tp", start..end, &avps)?;
            unit.message(msg);
        }
        Ok(Handoff::none())
    }
}
