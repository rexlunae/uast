use crate::wire::group;
use crate::{NetError, UnitWriter};
use uast_core::{ByteOrder, NodeId};

/// Reads a DCE/RPC PDU's numbers, UUIDs and syntaxes in the order its
/// data representation names.
pub(super) struct Reader {
    order: ByteOrder,
}

impl Reader {
    /// A reader for numbers in `order`.
    pub(super) fn new(order: ByteOrder) -> Self {
        Self { order }
    }

    pub(super) fn int(
        &self,
        unit: &UnitWriter<'_>,
        at: usize,
        width: usize,
    ) -> Result<u64, NetError> {
        Ok(match width {
            1 => u64::from(unit.u8(at)?),
            2 => u64::from(unit.u16_in(at, self.order)?),
            _ => u64::from(unit.u32_in(at, self.order)?),
        })
    }

    pub(super) fn field(
        &self,
        unit: &mut UnitWriter<'_>,
        name: &str,
        at: usize,
        width: usize,
    ) -> Result<(NodeId, u64), NetError> {
        let value = self.int(unit, at, width)?;
        Ok((unit.make_field(name, at..at + width, value)?, value))
    }

    /// A UUID's text form.
    pub(super) fn uuid(
        &self,
        unit: &mut UnitWriter<'_>,
        name: &str,
        at: usize,
    ) -> Result<NodeId, NetError> {
        let bytes = unit.slice(at..at + 16)?;
        let text = format!(
            "{:08x}-{:04x}-{:04x}-{}-{}",
            self.int(unit, at, 4)?,
            self.int(unit, at + 4, 2)?,
            self.int(unit, at + 6, 2)?,
            hex(&bytes[8..10]),
            hex(&bytes[10..16])
        );
        unit.make_field(name, at..at + 16, text)
    }

    /// A syntax: a UUID and a version.
    pub(super) fn syntax(
        &self,
        unit: &mut UnitWriter<'_>,
        name: &str,
        at: usize,
    ) -> Result<NodeId, NetError> {
        let children = [
            self.uuid(unit, "uuid", at)?,
            self.field(unit, "version", at + 16, 4)?.0,
        ];
        group(unit, name, at..at + 20, &children)
    }
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
