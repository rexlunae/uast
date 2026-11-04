//! The byte source a container is read from.

use std::io::Read;

use crate::{GgufError, GgufLimits};

/// A cursor over a byte source that counts what it has read.
///
/// The reader never holds the file. A checkpoint is hundreds of gigabytes and
/// only its tables are wanted, so the source is a stream: every field is read
/// exactly, the position after the last table is where the payload begins, and
/// the payload is never touched.
pub(crate) struct Source<R> {
    reader: R,
    offset: u64,
    limits: GgufLimits,
}

impl<R: Read> Source<R> {
    /// A source over `reader`, with the bounds a declared length must respect.
    pub(crate) fn new(reader: R, limits: GgufLimits) -> Self {
        Self {
            reader,
            offset: 0,
            limits,
        }
    }

    /// How many bytes have been read, which is where the payload begins once the
    /// tables are in.
    pub(crate) const fn position(&self) -> u64 {
        self.offset
    }

    /// Reads exactly `buf`, or reports that the source ended.
    fn read_into(&mut self, buf: &mut [u8]) -> Result<(), GgufError> {
        self.reader.read_exact(buf).map_err(|error| {
            if error.kind() == std::io::ErrorKind::UnexpectedEof {
                GgufError::Truncated
            } else {
                GgufError::Io {
                    message: error.to_string(),
                }
            }
        })?;
        self.offset += buf.len() as u64;
        Ok(())
    }

    pub(crate) fn u8_of(&mut self) -> Result<u8, GgufError> {
        let mut byte = [0u8; 1];
        self.read_into(&mut byte)?;
        Ok(byte[0])
    }

    pub(crate) fn u16_of(&mut self) -> Result<u16, GgufError> {
        let mut bytes = [0u8; 2];
        self.read_into(&mut bytes)?;
        Ok(u16::from_le_bytes(bytes))
    }

    pub(crate) fn u32_of(&mut self) -> Result<u32, GgufError> {
        let mut bytes = [0u8; 4];
        self.read_into(&mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    /// A length or count, which the container writes as 64 bits.
    pub(crate) fn length_of(&mut self) -> Result<u64, GgufError> {
        let mut bytes = [0u8; 8];
        self.read_into(&mut bytes)?;
        Ok(u64::from_le_bytes(bytes))
    }

    pub(crate) fn i8_of(&mut self) -> Result<i8, GgufError> {
        Ok(self.u8_of()? as i8)
    }

    pub(crate) fn i16_of(&mut self) -> Result<i16, GgufError> {
        Ok(self.u16_of()? as i16)
    }

    pub(crate) fn i32_of(&mut self) -> Result<i32, GgufError> {
        Ok(self.u32_of()? as i32)
    }

    pub(crate) fn i64_of(&mut self) -> Result<i64, GgufError> {
        Ok(self.length_of()? as i64)
    }

    /// The four magic bytes.
    pub(crate) fn magic(&mut self) -> Result<[u8; 4], GgufError> {
        let mut magic = [0u8; 4];
        self.read_into(&mut magic)?;
        Ok(magic)
    }

    /// A length-prefixed UTF-8 string, refused if it is longer than the bound.
    pub(crate) fn string_of(&mut self) -> Result<String, GgufError> {
        let length = self.length_of()?;
        if length > self.limits.max_string_bytes {
            return Err(GgufError::Oversized {
                what: "string",
                declared: length,
                limit: self.limits.max_string_bytes,
            });
        }

        let length = usize::try_from(length).map_err(|_| GgufError::Truncated)?;
        let mut bytes = vec![0u8; length];
        self.read_into(&mut bytes)?;
        String::from_utf8(bytes).map_err(|_| GgufError::NotUtf8)
    }

    /// A count of elements, refused if it is larger than the bound.
    pub(crate) fn element_count(&mut self) -> Result<u64, GgufError> {
        let count = self.length_of()?;
        if count > self.limits.max_array_elements {
            return Err(GgufError::Oversized {
                what: "array",
                declared: count,
                limit: self.limits.max_array_elements,
            });
        }
        Ok(count)
    }

    /// A table count, refused if it is larger than the bound.
    ///
    /// Each entry a table declares costs a string and a value, so a stream that
    /// keeps supplying entries grows the reader without ever declaring a long
    /// string or a big array; the count itself has to be bounded.
    pub(crate) fn entry_count(&mut self, what: &'static str) -> Result<u64, GgufError> {
        let count = self.length_of()?;
        if count > self.limits.max_entries {
            return Err(GgufError::Oversized {
                what,
                declared: count,
                limit: self.limits.max_entries,
            });
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::Source;
    use crate::{GgufError, GgufLimits};

    fn source(bytes: &[u8]) -> Source<&[u8]> {
        Source::new(bytes, GgufLimits::default())
    }

    #[test]
    fn fields_are_read_little_endian_and_counted() {
        let mut source = source(&[0x01, 0x02, 0x00, 0x00, 0x03, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(source.u16_of(), Ok(0x0201));
        assert_eq!(source.u16_of(), Ok(0));
        assert_eq!(source.length_of(), Ok(3));
        assert_eq!(source.position(), 12);
    }

    #[test]
    fn a_short_source_is_truncated_rather_than_padding() {
        let mut source = source(&[0x01]);
        assert_eq!(source.u32_of(), Err(GgufError::Truncated));
    }

    #[test]
    fn a_string_longer_than_the_bound_is_refused_before_it_is_read() {
        // A length of eight, then only four bytes of it.
        let bytes = [8, 0, 0, 0, 0, 0, 0, 0, b'a', b'b', b'c', b'd'];
        let mut source = Source::new(&bytes[..], GgufLimits::new(4, 8, 8));
        assert_eq!(
            source.string_of(),
            Err(GgufError::Oversized {
                what: "string",
                declared: 8,
                limit: 4
            })
        );
    }

    #[test]
    fn a_string_is_read_whole() {
        let mut bytes = 5u64.to_le_bytes().to_vec();
        bytes.extend_from_slice(b"llama");
        assert_eq!(source(&bytes).string_of(), Ok("llama".to_string()));
    }

    #[test]
    fn an_array_count_beyond_the_bound_is_refused() {
        let bytes = 9u64.to_le_bytes();
        let mut source = Source::new(&bytes[..], GgufLimits::new(64, 8, 8));
        assert_eq!(
            source.element_count(),
            Err(GgufError::Oversized {
                what: "array",
                declared: 9,
                limit: 8
            })
        );
    }
}
