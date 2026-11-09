use crate::internet::bits;
use crate::wire::packed;
use crate::{Demux, Dissector, EtherType, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// Frame Relay (ITU-T Q.922, obsolete): the two-byte address with its
/// DLCI, command/response, congestion and discard-eligibility bits, then
/// either RFC 2427's multiprotocol encapsulation — the UI control byte and
/// a network-layer protocol id naming IP, IPv6, SNAP or an OSI protocol,
/// whose own first byte that id is — or Cisco's, an EtherType. Q.933
/// signaling on DLCI 0 and the LMI on DLCI 1023 stay bytes.
pub struct FrameRelay;

impl Dissector for FrameRelay {
    fn protocol(&self) -> GrammarName {
        "frame-relay".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let address = unit.u16(0)?;
        if address & 0x0100 != 0 || address & 0x0001 == 0 {
            return Err(NetError::Malformed(
                "a Frame Relay address that is not two bytes".into(),
            ));
        }
        // The DLCI's ten bits are split around the command/response and
        // extension bits, so it is a field of its own beside the flags.
        let dlci = (address >> 10) << 4 | (address >> 4) & 0x0F;
        let head = 0..2;
        let subfields = [
            unit.make_field("dlci", head.clone(), dlci)?,
            unit.make_bit_field(
                "command_response",
                head.clone(),
                bits(6, 1),
                (address >> 9) & 1,
            )?,
            unit.make_bit_field(
                "extended_address_0",
                head.clone(),
                bits(7, 1),
                (address >> 8) & 1,
            )?,
            unit.make_bit_field("fecn", head.clone(), bits(12, 1), (address >> 3) & 1)?,
            unit.make_bit_field("becn", head.clone(), bits(13, 1), (address >> 2) & 1)?,
            unit.make_bit_field(
                "discard_eligibility",
                head.clone(),
                bits(14, 1),
                (address >> 1) & 1,
            )?,
            unit.make_bit_field("extended_address_1", head.clone(), bits(15, 1), address & 1)?,
        ];
        let node = packed(unit, "address", head, address.into(), &subfields)?;
        unit.header.push(node);
        let len = unit.len();
        // DLCI 0 carries Q.933 signaling and DLCI 1023 the LMI: after the
        // UI control byte, a message whose protocol discriminator is its
        // own first byte, kept as bytes.
        if dlci == 0 || dlci == 1023 {
            let mut at = 2;
            if unit.u8(at)? == 0x03 {
                unit.field("control", at..at + 1, 0x03u8)?;
                at += 1;
            }
            return Ok(Handoff::opaque(at..len, PayloadReason::Undecoded));
        }
        if unit.u8(2)? != 0x03 {
            let kind = unit.u16(2)?;
            unit.field("ether_type", 2..4, kind)?;
            return Ok(Handoff::to(4..len, Demux::EtherType(EtherType(kind))));
        }
        unit.field("control", 2..3, 0x03u8)?;
        let mut at = 3;
        if unit.u8(at)? == 0 {
            unit.field("pad", at..at + 1, 0u8)?;
            at += 1;
        }
        let nlpid = unit.u8(at)?;
        let grammar = |name: &str| Demux::Grammar(name.parse().expect("listed"));
        Ok(match nlpid {
            0xCC | 0x8E => {
                unit.field("nlpid", at..at + 1, nlpid)?;
                let name = if nlpid == 0xCC { "ipv4" } else { "ipv6" };
                Handoff::to(at + 1..len, grammar(name))
            }
            0x80 => {
                unit.field("nlpid", at..at + 1, nlpid)?;
                Handoff::to(at + 1..len, grammar("snap"))
            }
            // An OSI protocol's id is its own first byte.
            0x81 | 0x82 => Handoff::to(at..len, grammar("clnp")),
            0x83 => Handoff::to(at..len, grammar("isis")),
            _ => {
                unit.field("nlpid", at..at + 1, nlpid)?;
                Handoff::opaque(at + 1..len, PayloadReason::Undecoded)
            }
        })
    }
}
