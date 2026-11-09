//! Just enough of Thrift's compact protocol to walk a Parquet footer.

/// A field's or element's wire type in the compact protocol.
pub(crate) type WireType = u8;

pub(crate) const BOOLEAN_TRUE: WireType = 1;
pub(crate) const BOOLEAN_FALSE: WireType = 2;
pub(crate) const BYTE: WireType = 3;
pub(crate) const I16: WireType = 4;
pub(crate) const I32: WireType = 5;
pub(crate) const I64: WireType = 6;
pub(crate) const DOUBLE: WireType = 7;
pub(crate) const BINARY: WireType = 8;
pub(crate) const LIST: WireType = 9;
pub(crate) const SET: WireType = 10;
pub(crate) const MAP: WireType = 11;
pub(crate) const STRUCT: WireType = 12;

/// How deep structures may nest before the reader gives up: a guard against a
/// footer built to exhaust the stack.
const DEPTH_LIMIT: usize = 64;

/// A cursor over compact-protocol bytes. Every read is bounds-checked and
/// returns `None` past the end or on a malformed value.
pub(crate) struct ThriftCursor<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) offset: usize,
}

impl<'a> ThriftCursor<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn byte(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.offset)?;
        self.offset += 1;
        Some(byte)
    }

    pub(crate) fn varint(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let byte = self.byte()?;
            if shift == 63 && byte > 1 {
                return None;
            }
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    pub(crate) fn zigzag(&mut self) -> Option<i64> {
        let value = self.varint()?;
        Some((value >> 1) as i64 ^ -((value & 1) as i64))
    }

    /// A binary or string value: its bytes and where they start.
    pub(crate) fn binary(&mut self) -> Option<(usize, &'a [u8])> {
        let length = usize::try_from(self.varint()?).ok()?;
        let start = self.offset;
        let end = start.checked_add(length)?;
        let bytes = self.bytes.get(start..end)?;
        self.offset = end;
        Some((start, bytes))
    }

    /// The next field header inside a struct: its id and wire type, or `None`
    /// at the stop byte. `last` is the previous field's id.
    pub(crate) fn field(&mut self, last: i16) -> Option<Option<(i16, WireType)>> {
        let header = self.byte()?;
        if header == 0 {
            return Some(None);
        }
        let delta = header >> 4;
        let id = if delta == 0 {
            i16::try_from(self.zigzag()?).ok()?
        } else {
            last.checked_add(i16::from(delta))?
        };
        Some(Some((id, header & 0x0f)))
    }

    /// A list or set header: its size and element type.
    pub(crate) fn list(&mut self) -> Option<(usize, WireType)> {
        let header = self.byte()?;
        let size = match header >> 4 {
            15 => usize::try_from(self.varint()?).ok()?,
            size => usize::from(size),
        };
        // Every element takes at least one byte.
        (size <= self.bytes.len() - self.offset).then_some((size, header & 0x0f))
    }

    /// Steps over one value of the given type.
    pub(crate) fn skip(&mut self, wire: WireType) -> Option<()> {
        self.skip_at(wire, 0)
    }

    fn skip_at(&mut self, wire: WireType, depth: usize) -> Option<()> {
        if depth > DEPTH_LIMIT {
            return None;
        }
        match wire {
            BOOLEAN_TRUE | BOOLEAN_FALSE => {}
            BYTE => {
                self.byte()?;
            }
            I16 | I32 | I64 => {
                self.varint()?;
            }
            DOUBLE => {
                let end = self.offset.checked_add(8)?;
                self.bytes.get(self.offset..end)?;
                self.offset = end;
            }
            BINARY => {
                self.binary()?;
            }
            LIST | SET => {
                let (size, element) = self.list()?;
                for _ in 0..size {
                    // A boolean element is a whole byte, not a header nibble.
                    if matches!(element, BOOLEAN_TRUE | BOOLEAN_FALSE) {
                        self.byte()?;
                    } else {
                        self.skip_at(element, depth + 1)?;
                    }
                }
            }
            MAP => {
                let size = usize::try_from(self.varint()?).ok()?;
                if size > 0 {
                    if size > self.bytes.len() - self.offset {
                        return None;
                    }
                    let types = self.byte()?;
                    for _ in 0..size {
                        self.skip_at(types >> 4, depth + 1)?;
                        self.skip_at(types & 0x0f, depth + 1)?;
                    }
                }
            }
            STRUCT => {
                let mut last = 0;
                while let Some((id, wire)) = self.field(last)? {
                    self.skip_at(wire, depth + 1)?;
                    last = id;
                }
            }
            _ => return None,
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_and_skipped() {
        // struct { 1: i32 = -3, 2: binary "ab", 3: list<i64> [1, 2], 5: struct {} }
        let bytes = [
            0x15, 0x05, 0x18, 0x02, b'a', b'b', 0x19, 0x26, 0x02, 0x04, 0x2c, 0x00, 0x00,
        ];
        let mut cursor = ThriftCursor::new(&bytes);
        assert_eq!(cursor.field(0), Some(Some((1, I32))));
        assert_eq!(cursor.zigzag(), Some(-3));
        assert_eq!(cursor.field(1), Some(Some((2, BINARY))));
        assert_eq!(cursor.binary(), Some((4, &b"ab"[..])));
        let mut whole = ThriftCursor::new(&bytes);
        assert_eq!(whole.skip(STRUCT), Some(()));
        assert_eq!(whole.offset, bytes.len());
    }

    #[test]
    fn malformed_values_stop_the_cursor() {
        assert_eq!(ThriftCursor::new(&[0x18, 0x09, b'a']).skip(STRUCT), None);
        assert_eq!(ThriftCursor::new(&[0xff; 11]).varint(), None);
        // A list claiming more elements than there are bytes.
        assert_eq!(ThriftCursor::new(&[0xf9, 0xff, 0x7f]).skip(LIST), None);
        // Nesting past the limit.
        assert_eq!(ThriftCursor::new(&[0x1c; 200]).skip(STRUCT), None);
    }
}
