//! A byte source a disk image is read from, addressed rather than streamed.

use std::io::{Read, Seek, SeekFrom};

use crate::DiskError;

/// The largest structure this reader will allocate for.
///
/// The biggest table in the images here is a level-1 table of a 64 GB qcow2
/// image at 8 KiB, so a mebibyte is far past any real structure — it is the line
/// past which a declared size is a mistake or an attack.
pub(crate) const MAX_STRUCTURE_BYTES: u64 = 1 << 20;

/// A seekable image, read by address.
///
/// A disk image is not a stream that is walked once: every structure is found at
/// an offset some other structure named, so the source seeks and reads at
/// addresses, and every read is checked against the length of the image first.
pub(crate) struct Source<R> {
    reader: R,
    length: u64,
}

impl<R: Read + Seek> Source<R> {
    /// Opens an image, asking how long it is before anything is read.
    pub(crate) fn open(mut reader: R) -> Result<Self, DiskError> {
        let length = reader.seek(SeekFrom::End(0)).map_err(io)?;
        Ok(Self { reader, length })
    }

    /// Reads exactly `buf` from `offset`.
    pub(crate) fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), DiskError> {
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or(DiskError::Truncated)?;
        if end > self.length {
            return Err(DiskError::OutOfBounds {
                what: "read",
                offset,
                length: buf.len() as u64,
            });
        }

        self.reader.seek(SeekFrom::Start(offset)).map_err(io)?;
        self.reader.read_exact(buf).map_err(|error| {
            if error.kind() == std::io::ErrorKind::UnexpectedEof {
                DiskError::Truncated
            } else {
                io(error)
            }
        })
    }

    /// How many bytes the source holds.
    pub(crate) fn length(&self) -> u64 {
        self.length
    }

    /// A 64-bit field the format writes big-endian, as qcow2 does.
    pub(crate) fn u64_be_at(&mut self, offset: u64) -> Result<u64, DiskError> {
        let mut bytes = [0u8; 8];
        self.read_at(offset, &mut bytes)?;
        Ok(u64::from_be_bytes(bytes))
    }

    /// `count` bytes at `offset`, refused if that is more than a structure may be.
    pub(crate) fn bytes_at(
        &mut self,
        offset: u64,
        count: u64,
        what: &'static str,
    ) -> Result<Vec<u8>, DiskError> {
        if count > MAX_STRUCTURE_BYTES {
            return Err(DiskError::Oversized {
                what,
                declared: count,
                limit: MAX_STRUCTURE_BYTES,
            });
        }
        let count = usize::try_from(count).map_err(|_| DiskError::Truncated)?;
        let mut bytes = vec![0u8; count];
        self.read_at(offset, &mut bytes)?;
        Ok(bytes)
    }
}

/// A stream that failed for a reason that is not its end.
fn io(error: std::io::Error) -> DiskError {
    DiskError::Io {
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::Source;
    use crate::DiskError;
    use std::io::Cursor;

    fn source(bytes: &[u8]) -> Source<Cursor<&[u8]>> {
        Source::open(Cursor::new(bytes)).expect("a source")
    }

    #[test]
    fn a_read_past_the_end_is_refused_rather_than_short() {
        let mut source = source(&[0u8; 4]);

        let mut eight = [0u8; 8];
        assert_eq!(
            source.read_at(0, &mut eight),
            Err(DiskError::OutOfBounds {
                what: "read",
                offset: 0,
                length: 8
            })
        );

        // An address past the end is refused the same way.
        let mut one = [0u8; 1];
        assert_eq!(
            source.read_at(9, &mut one),
            Err(DiskError::OutOfBounds {
                what: "read",
                offset: 9,
                length: 1
            })
        );
    }

    #[test]
    fn a_structure_longer_than_the_bound_is_refused_before_it_is_read() {
        let mut source = source(&[0u8; 64]);

        assert_eq!(
            source.bytes_at(0, 1 << 30, "table"),
            Err(DiskError::Oversized {
                what: "table",
                declared: 1 << 30,
                limit: super::MAX_STRUCTURE_BYTES
            })
        );
        assert_eq!(source.bytes_at(0, 8, "table").map(|b| b.len()), Ok(8));
    }
}
