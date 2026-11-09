//! A FlatBuffers table, read field by field.

use crate::HeaderError;

/// A FlatBuffers table inside the header: where it is and where its vtable is.
#[derive(Clone, Copy)]
pub(crate) struct Table<'a> {
    bytes: &'a [u8],
    at: usize,
    vtable: usize,
    vtable_length: usize,
}

impl<'a> Table<'a> {
    pub(crate) fn at(bytes: &'a [u8], at: usize) -> Result<Self, HeaderError> {
        let soffset = i32::from_le_bytes(read::<4>(bytes, at)?);
        let vtable = (at as i64 - i64::from(soffset)) as usize;
        let vtable_length = usize::from(u16::from_le_bytes(read::<2>(bytes, vtable)?));
        if vtable_length < 4 || vtable + vtable_length > bytes.len() {
            return Err(HeaderError::BadStructure {
                offset: vtable,
                expected: "a FlatBuffers vtable",
            });
        }
        Ok(Self {
            bytes,
            at,
            vtable,
            vtable_length,
        })
    }

    /// Where a field's value is, when the table has it.
    pub(crate) fn field(&self, index: usize) -> Option<usize> {
        let entry = 4 + 2 * index;
        if entry + 2 > self.vtable_length {
            return None;
        }
        let offset = u16::from_le_bytes(read::<2>(self.bytes, self.vtable + entry).ok()?);
        (offset != 0).then_some(self.at + usize::from(offset))
    }

    /// Where an offset field points.
    pub(crate) fn target(&self, index: usize) -> Result<Option<usize>, HeaderError> {
        let Some(at) = self.field(index) else {
            return Ok(None);
        };
        let offset = u32::from_le_bytes(read::<4>(self.bytes, at)?) as usize;
        Ok(Some(at + offset))
    }

    /// A string field: its text and the span of its bytes.
    pub(crate) fn string(
        &self,
        index: usize,
    ) -> Result<Option<(String, usize, usize)>, HeaderError> {
        let Some(at) = self.target(index)? else {
            return Ok(None);
        };
        let length = u32::from_le_bytes(read::<4>(self.bytes, at)?) as usize;
        let start = at + 4;
        let text = self.bytes.get(start..start.saturating_add(length)).ok_or(
            HeaderError::BadStructure {
                offset: at,
                expected: "a string inside the header",
            },
        )?;
        // FlatBuffers strings are UTF-8.
        let text = std::str::from_utf8(text).map_err(|_| HeaderError::BadStructure {
            offset: start,
            expected: "UTF-8 text",
        })?;
        Ok(Some((text.to_string(), start, start + length)))
    }

    /// A vector field: its length and where its elements start.
    pub(crate) fn vector(&self, index: usize) -> Result<Option<(usize, usize)>, HeaderError> {
        let Some(at) = self.target(index)? else {
            return Ok(None);
        };
        let length = u32::from_le_bytes(read::<4>(self.bytes, at)?) as usize;
        Ok(Some((length, at + 4)))
    }

    pub(crate) fn byte(&self, index: usize) -> Result<Option<(u8, usize)>, HeaderError> {
        self.field(index)
            .map(|at| Ok((read::<1>(self.bytes, at)?[0], at)))
            .transpose()
    }
}

pub(crate) fn read<const N: usize>(bytes: &[u8], at: usize) -> Result<[u8; N], HeaderError> {
    at.checked_add(N)
        .and_then(|end| bytes.get(at..end))
        .map(|slice| slice.try_into().expect("N bytes"))
        .ok_or(HeaderError::BadStructure {
            offset: at,
            expected: "a value inside the header",
        })
}
