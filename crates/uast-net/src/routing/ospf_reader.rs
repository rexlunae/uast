use super::ospf::lsa_body;
use super::{header_v4, v4};
use crate::internet::bits;
use crate::wire::{bytes, number};
use crate::{NetError, UnitWriter};
use std::ops::Range;
use uast_core::NodeId;

/// Reads the bodies of OSPF packets of one version.
pub(super) struct Reader {
    v3: bool,
}

impl Reader {
    /// A reader for version 3, or else version 2.
    pub(super) fn new(v3: bool) -> Self {
        Self { v3 }
    }

    pub(super) fn hello(
        &self,
        unit: &mut UnitWriter<'_>,
        body: Range<usize>,
    ) -> Result<(), NetError> {
        let at = body.start;
        if body.len() < 20 || !(body.len() - 20).is_multiple_of(4) {
            return Err(NetError::Malformed("an OSPF Hello's length".into()));
        }
        if self.v3 {
            unit.field("interface_id", at..at + 4, unit.u32(at)?)?;
            unit.field("router_priority", at + 4..at + 5, unit.u8(at + 4)?)?;
            unit.field(
                "options",
                at + 5..at + 8,
                crate::wire::uint(unit, at + 5, 3)?,
            )?;
            unit.field("hello_interval", at + 8..at + 10, unit.u16(at + 8)?)?;
            unit.field("router_dead_interval", at + 10..at + 12, unit.u16(at + 10)?)?;
        } else {
            header_v4(unit, "network_mask", at)?;
            unit.field("hello_interval", at + 4..at + 6, unit.u16(at + 4)?)?;
            unit.field("options", at + 6..at + 7, unit.u8(at + 6)?)?;
            unit.field("router_priority", at + 7..at + 8, unit.u8(at + 7)?)?;
            unit.field("router_dead_interval", at + 8..at + 12, unit.u32(at + 8)?)?;
        }
        header_v4(unit, "designated_router", at + 12)?;
        header_v4(unit, "backup_designated_router", at + 16)?;
        for start in (at + 20..body.end).step_by(4) {
            header_v4(unit, "neighbor", start)?;
        }
        Ok(())
    }

    pub(super) fn description(
        &self,
        unit: &mut UnitWriter<'_>,
        body: Range<usize>,
    ) -> Result<(), NetError> {
        let at = body.start;
        let (flags_at, next) = if self.v3 {
            unit.field("reserved", at..at + 1, unit.u8(at)?)?;
            unit.field(
                "options",
                at + 1..at + 4,
                crate::wire::uint(unit, at + 1, 3)?,
            )?;
            unit.field("interface_mtu", at + 4..at + 6, unit.u16(at + 4)?)?;
            unit.field("reserved2", at + 6..at + 7, unit.u8(at + 6)?)?;
            (at + 7, at + 8)
        } else {
            unit.field("interface_mtu", at..at + 2, unit.u16(at)?)?;
            unit.field("options", at + 2..at + 3, unit.u8(at + 2)?)?;
            (at + 3, at + 4)
        };
        unit.packed(
            "flags",
            flags_at..flags_at + 1,
            &[
                ("reserved", bits(0, 5)),
                ("init", bits(5, 1)),
                ("more", bits(6, 1)),
                ("master", bits(7, 1)),
            ],
        )?;
        unit.field("dd_sequence_number", next..next + 4, unit.u32(next)?)?;
        self.headers(unit, next + 4..body.end)
    }

    pub(super) fn request(
        &self,
        unit: &mut UnitWriter<'_>,
        body: Range<usize>,
    ) -> Result<(), NetError> {
        if !body.len().is_multiple_of(12) {
            return Err(NetError::Malformed(
                "OSPF Link State Request entries".into(),
            ));
        }
        for at in body.step_by(12) {
            let kind = if self.v3 {
                vec![
                    number(unit, "reserved", at, 2)?.0,
                    number(unit, "ls_type", at + 2, 2)?.0,
                ]
            } else {
                vec![number(unit, "ls_type", at, 4)?.0]
            };
            let mut fields = kind;
            fields.push(v4(unit, "link_state_id", at + 4)?);
            fields.push(v4(unit, "advertising_router", at + 8)?);
            let ls_type = unit.u16(at + 2)?;
            unit.option(ls_type, at..at + 12, &fields)?;
        }
        Ok(())
    }

    pub(super) fn update(
        &self,
        unit: &mut UnitWriter<'_>,
        body: Range<usize>,
    ) -> Result<(), NetError> {
        let at = body.start;
        let count = unit.u32(at)?;
        unit.field("number_of_lsas", at..at + 4, count)?;
        let mut cursor = at + 4;
        for _ in 0..count {
            let length = usize::from(unit.u16(cursor + 18)?);
            let end = cursor + length;
            if length < 20 || end > body.end {
                return Err(NetError::Malformed("an OSPF LSA's length".into()));
            }
            self.advertisement(unit, cursor..end)?;
            cursor = end;
        }
        if cursor != body.end {
            return Err(NetError::Malformed(
                "bytes after an OSPF Update's LSAs".into(),
            ));
        }
        Ok(())
    }

    /// LSA headers, each an option, filling `body`.
    pub(super) fn headers(
        &self,
        unit: &mut UnitWriter<'_>,
        body: Range<usize>,
    ) -> Result<(), NetError> {
        if !body.len().is_multiple_of(20) {
            return Err(NetError::Malformed("OSPF LSA headers".into()));
        }
        for at in body.step_by(20) {
            let (kind, fields) = self.lsa_header(unit, at)?;
            unit.option(kind, at..at + 20, &fields)?;
        }
        Ok(())
    }

    /// An LSA header's fields and its type.
    fn lsa_header(
        &self,
        unit: &mut UnitWriter<'_>,
        at: usize,
    ) -> Result<(u16, Vec<NodeId>), NetError> {
        let mut fields = vec![number(unit, "ls_age", at, 2)?.0];
        let kind = if self.v3 {
            fields.push(number(unit, "ls_type", at + 2, 2)?.0);
            unit.u16(at + 2)?
        } else {
            fields.push(number(unit, "options", at + 2, 1)?.0);
            fields.push(number(unit, "ls_type", at + 3, 1)?.0);
            u16::from(unit.u8(at + 3)?)
        };
        fields.push(v4(unit, "link_state_id", at + 4)?);
        fields.push(v4(unit, "advertising_router", at + 8)?);
        fields.push(number(unit, "ls_sequence_number", at + 12, 4)?.0);
        fields.push(number(unit, "ls_checksum", at + 16, 2)?.0);
        fields.push(number(unit, "length", at + 18, 2)?.0);
        Ok((kind, fields))
    }

    /// One LSA, header and body, as an option.
    fn advertisement(
        &self,
        unit: &mut UnitWriter<'_>,
        range: Range<usize>,
    ) -> Result<(), NetError> {
        let (kind, mut fields) = self.lsa_header(unit, range.start)?;
        let body = range.start + 20..range.end;
        let mark = unit.mark();
        let read = if self.v3 {
            Err(NetError::Malformed("kept as bytes".into()))
        } else {
            lsa_body(unit, kind, body.clone())
        };
        match read {
            Ok(nodes) => fields.extend(nodes),
            Err(NetError::Tree(error)) => return Err(NetError::Tree(error)),
            Err(_) => {
                unit.rollback(mark);
                if !body.is_empty() {
                    fields.push(bytes(unit, "body", body)?);
                }
            }
        }
        unit.option(kind, range, &fields)?;
        Ok(())
    }
}
