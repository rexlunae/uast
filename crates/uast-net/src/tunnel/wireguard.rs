use crate::wire::bytes;
use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// WireGuard over UDP: a message type and three reserved bytes, then the
/// handshake initiation, the handshake response, the cookie reply or
/// transport data, each its fixed layout. Indices and counters are
/// little-endian, as the protocol writes every integer. Keys, MACs and
/// the encrypted fields stay bytes; transport data is an encrypted payload.
pub struct WireGuard;

impl Dissector for WireGuard {
    fn protocol(&self) -> GrammarName {
        "wireguard".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let kind = unit.u8(0)?;
        let layout: &[(&str, usize)] = match kind {
            1 => &[
                ("sender_index", 4),
                ("unencrypted_ephemeral", 32),
                ("encrypted_static", 48),
                ("encrypted_timestamp", 28),
                ("mac1", 16),
                ("mac2", 16),
            ],
            2 => &[
                ("sender_index", 4),
                ("receiver_index", 4),
                ("unencrypted_ephemeral", 32),
                ("encrypted_nothing", 16),
                ("mac1", 16),
                ("mac2", 16),
            ],
            3 => &[
                ("receiver_index", 4),
                ("nonce", 24),
                ("encrypted_cookie", 32),
            ],
            4 => &[("receiver_index", 4), ("counter", 8)],
            _ => {
                return Err(NetError::Malformed(format!(
                    "WireGuard message type {kind}"
                )));
            }
        };
        let size = 4 + layout.iter().map(|(_, width)| width).sum::<usize>();
        let len = unit.len();
        // A transport message is its header, then at least the tag that
        // seals an empty keepalive.
        let fits = if kind == 4 {
            len >= size + 16
        } else {
            len == size
        };
        if !fits {
            return Err(NetError::Malformed(format!(
                "a WireGuard message of type {kind} in {len} bytes"
            )));
        }
        unit.field("message_type", 0..1, kind)?;
        unit.field("reserved", 1..4, crate::wire::uint(unit, 1, 3)?)?;
        let mut at = 4;
        for &(name, width) in layout {
            let range = at..at + width;
            match width {
                4 => {
                    unit.field(name, range, unit.u32(at)?)?;
                }
                8 => {
                    unit.field(name, range, unit.u64(at)?)?;
                }
                _ => {
                    let node = bytes(unit, name, range)?;
                    unit.header.push(node);
                }
            }
            at += width;
        }
        if kind == 4 {
            Ok(Handoff::opaque(at..len, PayloadReason::Encrypted))
        } else {
            Ok(Handoff::none())
        }
    }
}
