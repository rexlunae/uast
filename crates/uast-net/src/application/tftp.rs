use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// TFTP (RFC 1350, with options from RFC 2347): an opcode, then for a read
/// or write request a file name, a mode and option pairs, each text ending in
/// a NUL; for data a block number and up to 512 bytes; for an
/// acknowledgment a block number; for an error a code and a message; for an
/// option acknowledgment option pairs.
pub struct Tftp;

impl Dissector for Tftp {
    fn protocol(&self) -> GrammarName {
        "tftp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let opcode = unit.u16(0)?;
        unit.field("opcode", 0..2, opcode)?;
        match opcode {
            1 | 2 => {
                let at = string(unit, "filename", 2)?;
                let at = string(unit, "mode", at)?;
                pairs(unit, at)?;
            }
            3 => {
                unit.field("block", 2..4, unit.u16(2)?)?;
                return Ok(Handoff::opaque(4..unit.len(), PayloadReason::Data));
            }
            4 => {
                unit.field("block", 2..4, unit.u16(2)?)?;
            }
            5 => {
                unit.field("error_code", 2..4, unit.u16(2)?)?;
                string(unit, "message", 4)?;
            }
            6 => pairs(unit, 2)?,
            _ => return Err(NetError::Malformed(format!("TFTP opcode {opcode}"))),
        }
        Ok(Handoff::none())
    }
}

/// A NUL-terminated string from `at`, the NUL in its span; returns where the
/// next begins.
fn string(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<usize, NetError> {
    let bytes = unit.slice(at..unit.len())?;
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(NetError::Truncated {
            offset: at,
            needed: bytes.len() + 1,
            available: bytes.len(),
        })?;
    let text = String::from_utf8_lossy(&bytes[..end]).into_owned();
    unit.field(name, at..at + end + 1, text)?;
    Ok(at + end + 1)
}

/// Option names and values to the end of the packet.
fn pairs(unit: &mut UnitWriter<'_>, mut at: usize) -> Result<(), NetError> {
    while at < unit.len() {
        at = string(unit, "option", at)?;
        at = string(unit, "value", at)?;
    }
    Ok(())
}
